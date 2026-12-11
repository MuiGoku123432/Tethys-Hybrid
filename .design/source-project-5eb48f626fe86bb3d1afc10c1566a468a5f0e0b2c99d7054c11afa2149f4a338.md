//! Finite-world steps that run after whole-world tectonics, and the world
//! orchestrator: world creation (history, cut, broad pass, their files) and
//! the background builder that fills in regions nearest a focus first.
//!
//! The builder owns the region queue. Workers take the queued region nearest
//! the focus, which the caller may move at any time; before each region they
//! check free space on the cache's disk and pause while it is low. A region
//! whose build fails is marked failed and the rest go on. On start, stale
//! temp files are swept and regions whose file is already at its keyed path
//! count as done, so a restart resumes from whatever is cached.
//!
//! A restart of the builder creates the world again rather than reading it
//! back from disk: the history is deterministic in the seed and the world key
//! and is not stored there, so the history and broad pass are recomputed (and
//! the broad files rewritten with the same bytes) before the remaining
//! regions build. The game session ([`session::OpenWorld`]) instead stores the
//! history fields regions read as a sidecar ([`inputs`]) and reopens from it.

pub mod belts;
pub mod cut;
pub mod cut_rule;
pub mod erodibility;
pub mod files;
pub mod inputs;
pub mod preview;
pub mod relief_cap;
pub mod residual;
pub mod rifts;
pub mod sample;
pub mod seas;
pub mod session;
pub mod uplift_epochs;

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::{Condvar, Mutex, MutexGuard};
use std::time::Duration;

use crate::params::{Overrides, ParamError, REGION_CORE_BLOCKS, WorldMapParams, resolve_section};
use crate::pipeline::{EngineError, WorldDirs, WorldSpec, sweep_tmp};
use crate::stages::broad::{
    Broad, BroadFiles, BroadParams, broad_pass, broad_world_key_with_cut, write_broad,
};
use crate::stages::region::{RegionWorld, region_key_of, write_region};
use crate::stages::tectonics::history::{WorldHistory, world_params};
use crate::stages::tectonics::{
    HistoryParams, PhysicalParams, TectonicsParams, world_history_reporting,
};
use cut::Crop;
use cut_rule::CutParams;

/// Everything that decides a world's bytes, resolved from the overrides.
#[derive(Debug, Clone)]
pub struct WorldConfig {
    pub spec: WorldSpec,
    /// Canonical bytes of the `world_map` section.
    pub map_bytes: Vec<u8>,
    pub tectonics: TectonicsParams,
    /// Canonical bytes of the effective world tectonics parameters: the
    /// `tectonics` section with the world-only deltas of `world_params`
    /// applied; the world key hashes these.
    pub tectonics_bytes: Vec<u8>,
    /// The world-only `physical` section: which rules make the swells and
    /// regimes, and the physical knobs.
    pub physical: PhysicalParams,
    /// Canonical bytes of the `physical` section; the world key hashes them.
    pub physical_bytes: Vec<u8>,
    /// The world-only `history` section: the rules that move the plates
    /// (DEC-P25-05); its legacy values are today's history.
    pub history: HistoryParams,
    /// Canonical bytes of the `history` section; the world key hashes them
    /// only when the section is not the default, so legacy keys don't move.
    pub history_bytes: Vec<u8>,
    /// The world-only `cut` section (plan 02.6-08): which cut rule places
    /// the playable square; its legacy value is today's cut.
    pub cut: CutParams,
    /// Canonical bytes of the `cut` section; the world key hashes them in
    /// the `cut` stage only when the section is not the default.
    pub cut_bytes: Vec<u8>,
    pub broad: BroadParams,
}

impl WorldConfig {
    /// Resolves the world of `seed` from the `world_map`, `tectonics`,
    /// `physical` and broad stage sections of `overrides`.
    pub fn resolve(seed: u64, overrides: &Overrides) -> Result<WorldConfig, EngineError> {
        let (map, map_bytes): (WorldMapParams, _) =
            resolve_section(overrides.section("world_map"), "world_map")?;
        let (tectonics, _): (TectonicsParams, _) =
            resolve_section(overrides.section("tectonics"), "tectonics")?;
        let tectonics_bytes =
            serde_json::to_vec(&world_params(&tectonics)).map_err(|e| ParamError {
                field: "tectonics".to_owned(),
                message: e.to_string(),
            })?;
        let (physical, physical_bytes): (PhysicalParams, _) =
            resolve_section(overrides.section("physical"), "physical")?;
        physical.validate()?;
        let (history, history_bytes): (HistoryParams, _) =
            resolve_section(overrides.section("history"), "history")?;
        history.validate()?;
        // Under the proportional history the coast cut is the default (plan
        // 02.6-11, DEC-P25-16): `cut_rule::section_in_force`.
        let cut_section = cut_rule::section_in_force(overrides.section("cut"), &history);
        let (cut, cut_bytes): (CutParams, _) = resolve_section(cut_section.as_ref(), "cut")?;
        cut.validate()?;
        // Plan 02.7-06: the relief cap's world-only fields of the `relief`
        // section come out before the broad stages resolve the rest; hashed
        // only when the cap is on. Plan 02.7-07 (DEC-P25-25): on by default
        // under the proportional history, `relief_cap::section_in_force`.
        let (stage_overrides, cap_fields) =
            overrides.split_fields(relief_cap::RELIEF_SECTION, &relief_cap::CAP_FIELDS);
        let mut broad = BroadParams::resolve(&stage_overrides)?;
        let cap_fields = relief_cap::section_in_force(cap_fields.as_ref(), &history);
        let (cap_params, cap_bytes) = relief_cap::ReliefCapParams::resolve(cap_fields.as_ref())?;
        if !cap_params.is_legacy() {
            broad.relief_cap_bytes = cap_bytes;
        }
        broad.relief_cap = cap_params;
        // Under the proportional history inland seas take the open sea's
        // margin by default (plan 02.6-11, DEC-P25-16): `seas::section_in_force`.
        let seas_section = seas::section_in_force(overrides.section("seas"), &history);
        let (sea_params, seas_bytes): (seas::SeaParams, _) =
            resolve_section(seas_section.as_ref(), "seas")?;
        sea_params.validate()?;
        if !sea_params.is_legacy() {
            broad.seas_bytes = seas_bytes;
        }
        broad.seas = sea_params;
        // Plan 02.7-05: the uplift is kept (`uplift_epochs`) only when asked
        // (`WorldConfig::keep_uplift`); legacy and kinematic worlds never
        // keep it.
        broad.keep_uplift = false;
        // Plan 02.7-04: the erodibility the kept uplift carries, the classes
        // by default under the proportional history (`erodibility`).
        broad.erodibility = erodibility::ErodibilityParams::resolve_in_force(overrides, &history)?;
        // Plan 02.7-05: the young-collision residual on the kept rate, on by
        // default under the proportional history only (DEC-P25-23; never
        // hashed): `residual::ResidualParams::resolve_in_force`.
        broad.residual = residual::ResidualParams::resolve_in_force(overrides, &history)?;
        // Plan 02.7-05: the belt bodies, the thin sheet by default under the
        // proportional history (DEC-P25-23), legacy otherwise; hashed only
        // when not legacy: `belts::section_in_force`.
        let belts_section =
            belts::section_in_force(overrides.section(belts::BELTS_SECTION), &history);
        let (belt_params, belts_bytes) = belts::BeltParams::resolve(belts_section.as_ref())?;
        if !belt_params.is_legacy() {
            broad.belts_bytes = belts_bytes;
        }
        broad.belts = belt_params;
        // Plan 02.7-07: the rift floors; hashed only when not legacy. Plan
        // 02.7-08 (DEC-P25-26): `stretch` by default under the proportional
        // history, legacy otherwise; the shoulders on by default there too
        // (DEC-P25-27), off otherwise: `rifts::section_in_force`.
        let rifts_section =
            rifts::section_in_force(overrides.section(rifts::RIFTS_SECTION), &history);
        let (rift_params, rifts_bytes) = rifts::RiftParams::resolve(rifts_section.as_ref())?;
        if !rift_params.is_legacy() {
            broad.rifts_bytes = rifts_bytes;
        }
        broad.rifts = rift_params;
        Ok(WorldConfig {
            spec: WorldSpec::new(seed, map.geometry()?),
            map_bytes,
            tectonics,
            tectonics_bytes,
            physical,
            physical_bytes,
            history,
            history_bytes,
            cut,
            cut_bytes,
            broad,
        })
    }

    /// Asks the broad pass to keep the uplift rate, erodibility and fabric
    /// and write them as the `uplift_epochs` sidecar (plan 02.7-05: written
    /// only when the preview, a report or Phase 3 asks), when `asked` and the
    /// history is not legacy. Not hashed: no key moves.
    pub fn keep_uplift(&mut self, asked: bool) {
        self.broad.keep_uplift = asked && !self.history.is_legacy();
    }

    /// The world key: names the world's cache directory.
    pub fn key(&self) -> [u8; 32] {
        broad_world_key_with_cut(
            &self.spec,
            &self.map_bytes,
            &self.tectonics_bytes,
            &self.physical_bytes,
            (!self.history.is_legacy()).then_some(&self.history_bytes[..]),
            (!self.cut.is_legacy()).then_some(&self.cut_bytes[..]),
            &self.broad,
        )
    }
}

/// The land and today's window the cut rules of `config` choose from:
/// land above sea level on the coarse domain (continental crust when the
/// domain is not 2-3-5 smooth), and `cut::choose_window`'s pick.
pub fn cut_input_land(history: &WorldHistory, config: &WorldConfig) -> Vec<bool> {
    crate::stages::broad::domain_land_above_sea(history, &config.broad.crust).unwrap_or_else(|| {
        history
            .continental_fraction
            .iter()
            .map(|&f| f >= 0.5)
            .collect()
    })
}

/// The choice of `rule` on `history` (plan 02.6-08's cut rules); `land` from
/// [`cut_input_land`].
pub fn cut_choice(
    history: &WorldHistory,
    config: &WorldConfig,
    land: &[bool],
    rule: cut_rule::CutRule,
) -> cut_rule::CutChoice {
    cut_choice_ranked(history, config, land, rule, config.cut.coast_rank)
}

/// [`cut_choice`] with the coast rule ranked by `coast_rank` whatever the
/// config says (the read-out shows both rankings on one history).
pub fn cut_choice_ranked(
    history: &WorldHistory,
    config: &WorldConfig,
    land: &[bool],
    rule: cut_rule::CutRule,
    coast_rank: cut_rule::CoastRank,
) -> cut_rule::CutChoice {
    let geometry = &config.spec.geometry;
    let n = geometry.domain_coarse_cells() as usize;
    let m = geometry.coarse_cells() as usize;
    let band = cut::band_cells(cut::BORDER_BAND_BLOCKS, crate::params::COARSE_CELL_BLOCKS);
    let today = cut::choose_window(&history.continental_fraction, n, m, band).offset;
    cut_rule::choose(
        rule,
        &cut_rule::CutInput {
            land,
            n,
            side: m,
            band,
            today,
            cell_km: history.cell_m / 1000.0,
            coast_rank,
        },
    )
}

/// The crop of `history` under `config`'s cut rule: today's cut, bit for
/// bit, under the legacy rule.
pub fn crop_of(history: &WorldHistory, config: &WorldConfig) -> Crop {
    if config.cut.is_legacy() {
        return Crop::from_history(history, &config.spec.geometry);
    }
    if config.cut.rule == cut_rule::CutRule::Coast
        && config.cut.drown_necks_m > 0.0
        && let Some(elevation) =
            crate::stages::broad::domain_structural_elevation_m(history, &config.broad.crust)
    {
        let land: Vec<bool> = elevation.iter().map(|&e| e > 0.0).collect();
        let choice = cut_choice(history, config, &land, config.cut.rule);
        let (choice, _) = with_necks_drowned(
            history,
            config,
            &elevation,
            choice,
            config.cut.drown_necks_m,
        );
        return crop_of_choice(history, config, choice);
    }
    let land = cut_input_land(history, config);
    let choice = cut_choice(history, config, &land, config.cut.rule);
    crop_of_choice(history, config, choice)
}

/// `choice` (the coast rule's) with the low necks of its kept land drowned
/// (`cut_rule::drown_necks`, plan 02.6-10's option (e)) at `below_m`, on the
/// coarse structural `elevation` of `history`; the necks and land cells
/// drowned. A choice with no border is returned as it is.
pub fn with_necks_drowned(
    history: &WorldHistory,
    config: &WorldConfig,
    elevation: &[f64],
    mut choice: cut_rule::CutChoice,
    below_m: f64,
) -> (cut_rule::CutChoice, (usize, usize)) {
    let Some(border) = choice.border.as_mut() else {
        return (choice, (0, 0));
    };
    let n = config.spec.geometry.domain_coarse_cells() as usize;
    let drowned = cut_rule::drown_necks(
        border,
        elevation,
        (n, choice.offset),
        history.cell_m / 1000.0,
        below_m,
        -crate::stages::crust::ABYSS_DEPTH_M,
    );
    choice.note.push_str(&format!(
        "; {} low necks drowned at {below_m:.0} m or less ({} land cells taken)",
        drowned.0, drowned.1
    ));
    (choice, drowned)
}

/// The crop of `choice` (a cut rule's window and border) on `history`.
pub fn crop_of_choice(
    history: &WorldHistory,
    config: &WorldConfig,
    choice: cut_rule::CutChoice,
) -> Crop {
    let geometry = &config.spec.geometry;
    let n = geometry.domain_coarse_cells() as usize;
    let m = geometry.coarse_cells() as usize;
    let band = cut::band_cells(cut::BORDER_BAND_BLOCKS, crate::params::COARSE_CELL_BLOCKS);
    let w = cut::measure_window(&history.continental_fraction, n, m, band, choice.offset);
    Crop::of_window(&w, choice.border)
}

/// A created world: its history and broad pass in memory, the broad files on
/// disk under `dirs`.
pub struct World {
    pub config: WorldConfig,
    pub key: [u8; 32],
    pub dirs: WorldDirs,
    pub history: WorldHistory,
    pub crop: Crop,
    pub broad: Broad,
    pub files: BroadFiles,
}

/// What a world open is doing. The numeric codes are the stage ids the mod's
/// loading screen maps to its text; they never change.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u32)]
pub enum Stage {
    /// Reading a stored world back.
    Reading = 1,
    /// The world history: one report per step.
    Tectonics = 2,
    /// Choosing the world edge.
    Cut = 3,
    /// The broad terrain pass.
    Broad = 4,
    /// Writing the broad tiles and sidecars.
    BroadFiles = 5,
    /// Writing the history sidecar.
    HistoryFiles = 6,
    /// Waiting for the regions around spawn (reported by the mod's spawn code).
    Spawn = 7,
}

impl Stage {
    /// The stage id.
    pub fn code(self) -> u32 {
        self as u32
    }

    /// The share of the whole creation this stage covers, as `(start, end)`
    /// percent. Weights come from the first measured creation (history about
    /// nine tenths of it); tune them only from a measured run.
    fn band(self) -> (u64, u64) {
        match self {
            Stage::Reading | Stage::Spawn => (0, 100),
            Stage::Tectonics => (0, 90),
            Stage::Cut => (90, 91),
            Stage::Broad => (91, 98),
            Stage::BroadFiles => (98, 99),
            Stage::HistoryFiles => (99, 100),
        }
    }
}

/// How far a world open is: `done` of `total` steps of `stage`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Progress {
    pub stage: Stage,
    pub done: u64,
    pub total: u64,
}

impl Progress {
    /// The overall percent, 0 to 100, in integer arithmetic. The creation
    /// stages share one rising scale; reading and the spawn wait are their own
    /// 0 to 100. No steps (`total` 0) is the end of the stage's band.
    pub fn percent(&self) -> u32 {
        let (start, end) = self.stage.band();
        let at = (end - start) * self.done.min(self.total);
        let at = start + at.checked_div(self.total).unwrap_or(end - start);
        u32::try_from(at.min(100)).unwrap_or(100)
    }
}

/// Creates the world of `config` under `out`: sweeps stale temp files from
/// its world and broad directories, runs the world history, the cut and the
/// broad pass, and writes the broad tiles and sidecars.
pub fn create_world(out: &Path, config: WorldConfig) -> Result<World, EngineError> {
    create_world_reporting(out, config, &|_| {})
}

/// [`create_world`] that tells `progress` how far it is: the history reports
/// after every step, the other stages before and after. Reports only: the
/// world is the same bytes.
// note: `tethys-viewer/src/world.rs` `create` is the second copy of these
// steps; it also cancels between them.
pub fn create_world_reporting(
    out: &Path,
    config: WorldConfig,
    progress: &dyn Fn(Progress),
) -> Result<World, EngineError> {
    let report = |stage, done, total| progress(Progress { stage, done, total });
    let key = config.key();
    let dirs = WorldDirs::new(out, config.spec.seed, &key);
    dirs.create()?;
    sweep_tmp(&dirs.world)?;
    sweep_tmp(&dirs.broad)?;
    report(Stage::Tectonics, 0, 1);
    let started = crate::timing::now();
    let history = world_history_reporting(
        &config.spec,
        &config.tectonics,
        &config.physical,
        &config.history,
        &|done, total| {
            report(Stage::Tectonics, done as u64, total as u64);
        },
    )?;
    crate::timing::lap("world history", started);
    report(Stage::Cut, 0, 1);
    let started = crate::timing::now();
    let crop = crop_of(&history, &config);
    crate::timing::lap("cut", started);
    report(Stage::Cut, 1, 1);
    report(Stage::Broad, 0, 1);
    let started = crate::timing::now();
    let broad = broad_pass(&config.spec, &history, &crop, &config.broad)?;
    crate::timing::lap("broad pass (all)", started);
    report(Stage::Broad, 1, 1);
    report(Stage::BroadFiles, 0, 1);
    let started = crate::timing::now();
    let files = write_broad(&dirs, &key, &config.spec, &crop, &broad, &config.broad)?;
    crate::timing::lap("broad files (write)", started);
    report(Stage::BroadFiles, 1, 1);
    Ok(World {
        config,
        key,
        dirs,
        history,
        crop,
        broad,
        files,
    })
}

/// The regions a builder fills in: a square grid of `side` regions a side
/// whose files go to `dir`.
pub trait RegionJobs: Sync {
    /// Regions per side of the grid.
    fn side(&self) -> u32;
    /// The directory region files are written to.
    fn dir(&self) -> &Path;
    /// Whether region `index` is already at its keyed path.
    fn cached(&self, index: (u32, u32)) -> bool;
    /// Whether region `index` is never built (the broad pass serves it).
    fn skipped(&self, index: (u32, u32)) -> bool;
    /// Builds region `index` and writes its file, returning its path.
    fn build(&self, index: (u32, u32)) -> Result<PathBuf, EngineError>;
}

/// The regions of a created world.
pub struct WorldRegions<'a> {
    world: &'a World,
    regions: RegionWorld<'a>,
    keys: Vec<[u8; 32]>,
}

impl<'a> WorldRegions<'a> {
    pub fn new(world: &'a World) -> WorldRegions<'a> {
        let spec = &world.config.spec;
        let side = spec.geometry.regions_per_side();
        let keys = (0..side * side)
            .map(|i| region_key_of(&world.key, spec, &world.files, (i % side, i / side)))
            .collect();
        WorldRegions {
            world,
            regions: RegionWorld::new(
                spec,
                &world.history,
                &world.crop,
                &world.broad,
                &world.config.broad,
            ),
            keys,
        }
    }

    fn key(&self, (x, z): (u32, u32)) -> &[u8; 32] {
        &self.keys[(z * self.side() + x) as usize]
    }

    /// The keyed path of region `index`'s file.
    pub fn path(&self, index: (u32, u32)) -> PathBuf {
        self.world.dirs.region_path(index, self.key(index))
    }
}

impl RegionJobs for WorldRegions<'_> {
    fn side(&self) -> u32 {
        self.world.config.spec.geometry.regions_per_side()
    }
    fn dir(&self) -> &Path {
        &self.world.dirs.regions
    }
    fn cached(&self, index: (u32, u32)) -> bool {
        self.path(index).exists()
    }
    fn skipped(&self, index: (u32, u32)) -> bool {
        self.regions.ocean_only(index)
    }
    fn build(&self, index: (u32, u32)) -> Result<PathBuf, EngineError> {
        let w = self.world;
        let core = self.regions.region(index);
        let (path, _) = write_region(
            &w.dirs,
            self.key(index),
            &w.config.spec,
            index,
            &core,
            &w.config.broad,
        )?;
        Ok(path)
    }
}

/// Only the listed regions of another set of jobs: every other region counts
/// as skipped, so a build fills in just these (a fixed comparison set, a
/// sample of a large world).
pub struct OnlyRegions<'a> {
    inner: &'a dyn RegionJobs,
    only: Vec<(u32, u32)>,
}

impl<'a> OnlyRegions<'a> {
    pub fn new(inner: &'a dyn RegionJobs, only: &[(u32, u32)]) -> OnlyRegions<'a> {
        OnlyRegions {
            inner,
            only: only.to_vec(),
        }
    }
}

/// Refuses a region selection with an index outside the `side` x `side` grid,
/// which [`OnlyRegions`] would otherwise skip silently: a build of it would
/// make nothing and still report success.
///
/// # Errors
///
/// [`EngineError::Param`] on field `only`, naming the first index off the grid.
pub fn check_in_grid(only: &[(u32, u32)], side: u32) -> Result<(), EngineError> {
    match only.iter().find(|&&(x, z)| x >= side || z >= side) {
        Some(&(x, z)) => Err(EngineError::Param(crate::params::ParamError {
            field: "only".to_owned(),
            message: format!("region {x},{z} is outside the {side} x {side} region grid"),
        })),
        None => Ok(()),
    }
}

impl RegionJobs for OnlyRegions<'_> {
    fn side(&self) -> u32 {
        self.inner.side()
    }
    fn dir(&self) -> &Path {
        self.inner.dir()
    }
    fn cached(&self, index: (u32, u32)) -> bool {
        self.inner.cached(index)
    }
    fn skipped(&self, index: (u32, u32)) -> bool {
        !self.only.contains(&index) || self.inner.skipped(index)
    }
    fn build(&self, index: (u32, u32)) -> Result<PathBuf, EngineError> {
        self.inner.build(index)
    }
}

/// Free space below which the builder pauses: 10 GiB.
pub const MIN_FREE_BYTES: u64 = 10 << 30;

/// How a build runs.
#[derive(Debug, Clone)]
pub struct BuildOptions {
    /// Regions built at once (at least 1).
    pub workers: usize,
    /// The builder pauses before a region while the disk holding the region
    /// directory has less free space than this.
    pub min_free_bytes: u64,
    /// How often a paused builder checks free space again.
    pub recheck: Duration,
}

impl Default for BuildOptions {
    fn default() -> Self {
        BuildOptions {
            workers: 1,
            min_free_bytes: MIN_FREE_BYTES,
            recheck: Duration::from_secs(10),
        }
    }
}

/// Where a region stands in a build.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RegionState {
    Queued,
    Building,
    Done,
    Skipped,
    Failed(String),
}

/// What a build reports as it goes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BuildEvent {
    /// Free space dropped below the threshold: no region starts until it
    /// recovers or the build is cancelled.
    Paused {
        free: u64,
        need: u64,
    },
    /// Free space is back above the threshold.
    Resumed {
        free: u64,
    },
    /// Free space cannot be read here, so it is not checked.
    SpaceUnknown {
        reason: String,
    },
    Started {
        index: (u32, u32),
    },
    Built {
        index: (u32, u32),
        path: PathBuf,
    },
    Failed {
        index: (u32, u32),
        error: String,
    },
}

/// The outcome of a build.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BuildSummary {
    /// Stale temp files removed on start.
    pub swept: u64,
    /// Regions already cached on start.
    pub cached: usize,
    pub skipped: usize,
    pub built: usize,
    pub failed: Vec<((u32, u32), String)>,
    /// Whether the build stopped on `cancel` with regions still queued.
    pub cancelled: bool,
}

struct Shared {
    /// Where players are, in playable blocks (x, z); never empty.
    foci: Vec<(i64, i64)>,
    /// Regions a caller is waiting for: built before any other.
    demanded: BTreeSet<(u32, u32)>,
    cancelled: bool,
    /// Why the builder cannot go on, when it cannot.
    failure: Option<String>,
    paused: bool,
    side: u32,
    states: Vec<RegionState>,
}

/// The handle a caller holds on a build: it moves the foci, demands regions,
/// waits for them, cancels, and reads each region's state.
pub struct BuildControl {
    shared: Mutex<Shared>,
    wake: Condvar,
}

impl BuildControl {
    /// A control whose build starts nearest playable block `focus` (x, z).
    pub fn new(focus: (i64, i64)) -> BuildControl {
        BuildControl {
            shared: Mutex::new(Shared {
                foci: vec![focus],
                demanded: BTreeSet::new(),
                cancelled: false,
                failure: None,
                paused: false,
                side: 0,
                states: Vec::new(),
            }),
            wake: Condvar::new(),
        }
    }

    fn lock(&self) -> MutexGuard<'_, Shared> {
        self.shared
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Moves the focus: the next region taken is the queued one nearest it.
    pub fn set_focus(&self, focus: (i64, i64)) {
        self.set_foci(&[focus]);
    }

    /// Replaces the foci (playable blocks, x and z): the next region taken is
    /// the queued one nearest any of them. An empty list changes nothing, so
    /// the last foci stay when no player is online.
    pub fn set_foci(&self, foci: &[(i64, i64)]) {
        if !foci.is_empty() {
            self.lock().foci = foci.to_vec();
        }
    }

    /// Asks for region `index` ahead of every region nobody waits for. A
    /// region that is already built or being built is left alone.
    pub fn demand(&self, index: (u32, u32)) {
        let mut s = self.lock();
        let side = s.side;
        let in_flight = side > 0
            && index.0 < side
            && index.1 < side
            && !matches!(
                s.states[(index.1 * side + index.0) as usize],
                RegionState::Queued
            );
        if !in_flight {
            s.demanded.insert(index);
        }
    }

    /// Blocks until region `index` is done, skipped or failed and returns that
    /// state; there is no time-out. A region still queued when the build is
    /// cancelled or failed, and a region off the grid, are errors naming the
    /// region.
    ///
    /// # Errors
    ///
    /// [`EngineError::Stage`] as above.
    pub fn wait(&self, index: (u32, u32)) -> Result<RegionState, EngineError> {
        let mut s = self.lock();
        loop {
            if s.side > 0 {
                if index.0 >= s.side || index.1 >= s.side {
                    return Err(region_error(
                        index,
                        &format!("is outside the {0} x {0} region grid", s.side),
                    ));
                }
                match &s.states[(index.1 * s.side + index.0) as usize] {
                    RegionState::Queued | RegionState::Building => {}
                    final_state => return Ok(final_state.clone()),
                }
            }
            if let Some(reason) = &s.failure {
                return Err(region_error(index, &format!("is not built: {reason}")));
            }
            let queued = s.side == 0
                || s.states[(index.1 * s.side + index.0) as usize] == RegionState::Queued;
            if s.cancelled && queued {
                return Err(region_error(
                    index,
                    "was not built: the build was cancelled",
                ));
            }
            s = self
                .wake
                .wait(s)
                .unwrap_or_else(std::sync::PoisonError::into_inner);
        }
    }

    /// Whether the builder is paused on low disk space.
    pub fn paused(&self) -> bool {
        self.lock().paused
    }

    /// Stops the build because it cannot go on, and wakes every waiter on an
    /// unbuilt region with an error carrying `reason`.
    pub fn fail(&self, reason: &str) {
        let mut s = self.lock();
        s.failure = Some(reason.to_owned());
        s.cancelled = true;
        drop(s);
        self.wake.notify_all();
    }

    /// Stops the build: no further region starts, and regions being built
    /// finish.
    pub fn cancel(&self) {
        self.lock().cancelled = true;
        self.wake.notify_all();
    }

    /// Each region's state, row-major (empty before the build starts).
    pub fn states(&self) -> Vec<RegionState> {
        self.lock().states.clone()
    }
}

/// Squared distance, in doubled blocks, from region `index`'s core centre to
/// `focus`.
fn distance2((x, z): (u32, u32), focus: (i64, i64)) -> i128 {
    let d = |c: u32, f: i64| {
        i128::from(2 * i64::from(c) + 1) * i128::from(REGION_CORE_BLOCKS) - 2 * i128::from(f)
    };
    d(x, focus.0).pow(2) + d(z, focus.1).pow(2)
}

/// Marks the queued region to build next as building and returns it: a
/// demanded region before any other, then the one nearest any focus (ties go
/// to the first in row-major order).
fn take_nearest(s: &mut Shared) -> Option<(u32, u32)> {
    let side = s.side;
    let index_of = |i: usize| (i as u32 % side, i as u32 / side);
    let i = (0..s.states.len())
        .filter(|&i| s.states[i] == RegionState::Queued)
        .min_by_key(|&i| {
            let index = index_of(i);
            let nearest = s.foci.iter().map(|&f| distance2(index, f)).min();
            (!s.demanded.contains(&index), nearest)
        })?;
    s.states[i] = RegionState::Building;
    Some(index_of(i))
}

/// A waiting caller's error: `what` happened to region `index`.
fn region_error(index: (u32, u32), what: &str) -> EngineError {
    EngineError::Stage {
        stage: "region",
        message: format!("region {},{} {what}", index.0, index.1),
    }
}

/// Free bytes available to this user on the disk holding `path`, or `None`
/// where this platform has no way to ask.
pub fn free_bytes(path: &Path) -> std::io::Result<Option<u64>> {
    free_bytes_impl(path)
}

#[cfg(unix)]
#[allow(clippy::unnecessary_cast)]
fn free_bytes_impl(path: &Path) -> std::io::Result<Option<u64>> {
    use std::os::unix::ffi::OsStrExt;
    let c = std::ffi::CString::new(path.as_os_str().as_bytes())
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidInput, e))?;
    // SAFETY: `c` is a NUL-terminated path and `stat` is a valid, writable
    // statvfs that statvfs fills on success.
    let mut stat: libc::statvfs = unsafe { std::mem::zeroed() };
    if unsafe { libc::statvfs(c.as_ptr(), &mut stat) } != 0 {
        return Err(std::io::Error::last_os_error());
    }
    Ok(Some(
        (stat.f_bavail as u64).saturating_mul(stat.f_frsize as u64),
    ))
}

#[cfg(not(unix))]
fn free_bytes_impl(_path: &Path) -> std::io::Result<Option<u64>> {
    Ok(None)
}

/// This process's peak resident memory so far in bytes, or `None` where this
/// platform has no way to ask; world reports record it per world width.
#[cfg(unix)]
#[allow(clippy::unnecessary_cast)]
pub fn peak_memory_bytes() -> Option<u64> {
    // SAFETY: `usage` is a valid, writable rusage that getrusage fills on
    // success.
    let mut usage: libc::rusage = unsafe { std::mem::zeroed() };
    if unsafe { libc::getrusage(libc::RUSAGE_SELF, &mut usage) } != 0 {
        return None;
    }
    let max = usage.ru_maxrss as u64;
    // macOS reports bytes, other unix systems kilobytes.
    Some(if cfg!(target_os = "macos") {
        max
    } else {
        max.saturating_mul(1024)
    })
}

/// The `PROCESS_MEMORY_COUNTERS` of the Win32 API (psapi.h); the sizes are
/// `SIZE_T`, pointer-sized.
#[cfg(windows)]
#[repr(C)]
struct ProcessMemoryCounters {
    cb: u32,
    page_fault_count: u32,
    peak_working_set_size: usize,
    working_set_size: usize,
    quota_peak_paged_pool_usage: usize,
    quota_paged_pool_usage: usize,
    quota_peak_non_paged_pool_usage: usize,
    quota_non_paged_pool_usage: usize,
    pagefile_usage: usize,
    peak_pagefile_usage: usize,
}

#[cfg(windows)]
#[link(name = "kernel32")]
unsafe extern "system" {
    /// The pseudo handle of this process (never needs closing).
    fn GetCurrentProcess() -> *mut core::ffi::c_void;
    /// psapi's `GetProcessMemoryInfo`, exported by kernel32 since Windows 7;
    /// non-zero on success.
    fn K32GetProcessMemoryInfo(
        process: *mut core::ffi::c_void,
        counters: *mut ProcessMemoryCounters,
        cb: u32,
    ) -> i32;
}

/// Windows has no `getrusage`: the peak working set is the closest counterpart
/// of the unix peak resident set.
#[cfg(windows)]
pub fn peak_memory_bytes() -> Option<u64> {
    let size = std::mem::size_of::<ProcessMemoryCounters>();
    let mut counters = ProcessMemoryCounters {
        cb: u32::try_from(size).ok()?,
        page_fault_count: 0,
        peak_working_set_size: 0,
        working_set_size: 0,
        quota_peak_paged_pool_usage: 0,
        quota_paged_pool_usage: 0,
        quota_peak_non_paged_pool_usage: 0,
        quota_non_paged_pool_usage: 0,
        pagefile_usage: 0,
        peak_pagefile_usage: 0,
    };
    // SAFETY: `counters` is a writable `PROCESS_MEMORY_COUNTERS` whose `cb`
    // is its size, and the pseudo handle of the current process is always
    // valid; the call fills `counters` when it returns non-zero.
    let ok = unsafe { K32GetProcessMemoryInfo(GetCurrentProcess(), &mut counters, counters.cb) };
    (ok != 0).then_some(counters.peak_working_set_size as u64)
}

#[cfg(not(any(unix, windows)))]
pub fn peak_memory_bytes() -> Option<u64> {
    None
}

/// Builds every queued region of `jobs` on `opts.workers` threads, nearest
/// `control`'s focus first, reporting through `events`, until every region
/// is done, skipped or failed or the build is cancelled.
///
/// On start it sweeps stale temp files from the region directory and counts
/// cached regions as done. Before each region a worker checks free space and
/// waits while it is below `opts.min_free_bytes`. A region whose build
/// returns an error or panics is marked failed and the others go on.
pub fn build_regions(
    jobs: &dyn RegionJobs,
    control: &BuildControl,
    opts: &BuildOptions,
    events: &(dyn Fn(&BuildEvent) + Sync),
) -> Result<BuildSummary, EngineError> {
    let mut summary = BuildSummary {
        swept: sweep_tmp(jobs.dir())?,
        ..BuildSummary::default()
    };
    let side = jobs.side();
    let states: Vec<RegionState> = (0..side * side)
        .map(|i| {
            let index = (i % side, i / side);
            if jobs.skipped(index) {
                RegionState::Skipped
            } else if jobs.cached(index) {
                RegionState::Done
            } else {
                RegionState::Queued
            }
        })
        .collect();
    summary.skipped = states
        .iter()
        .filter(|s| **s == RegionState::Skipped)
        .count();
    summary.cached = states.iter().filter(|s| **s == RegionState::Done).count();
    {
        let mut s = control.lock();
        s.side = side;
        s.states = states;
        s.paused = false;
    }
    control.wake.notify_all();
    if let Ok(None) = free_bytes(jobs.dir()) {
        events(&BuildEvent::SpaceUnknown {
            reason: "this platform cannot report free space".to_owned(),
        });
    }

    std::thread::scope(|scope| {
        for _ in 0..opts.workers.max(1) {
            scope.spawn(|| worker(jobs, control, opts, events));
        }
    });

    let s = control.lock();
    for (i, state) in s.states.iter().enumerate() {
        match state {
            RegionState::Failed(error) => summary
                .failed
                .push(((i as u32 % side, i as u32 / side), error.clone())),
            RegionState::Queued => summary.cancelled = true,
            _ => {}
        }
    }
    summary.built = s
        .states
        .iter()
        .filter(|st| **st == RegionState::Done)
        .count()
        - summary.cached;
    Ok(summary)
}

/// Waits while free space under `dir` is below the threshold; returns false
/// if the build was cancelled meanwhile.
fn wait_for_space(
    dir: &Path,
    control: &BuildControl,
    opts: &BuildOptions,
    events: &(dyn Fn(&BuildEvent) + Sync),
) -> bool {
    loop {
        let free = match free_bytes(dir) {
            Ok(Some(free)) => free,
            // Unknown here (reported once on start) or unreadable: not checked.
            Ok(None) | Err(_) => return !control.lock().cancelled,
        };
        let mut s = control.lock();
        if s.cancelled {
            return false;
        }
        if free >= opts.min_free_bytes {
            if s.paused {
                s.paused = false;
                drop(s);
                events(&BuildEvent::Resumed { free });
            }
            return true;
        }
        if !s.paused {
            s.paused = true;
            drop(s);
            events(&BuildEvent::Paused {
                free,
                need: opts.min_free_bytes,
            });
            s = control.lock();
        }
        if s.cancelled {
            return false;
        }
        drop(
            control
                .wake
                .wait_timeout(s, opts.recheck)
                .unwrap_or_else(std::sync::PoisonError::into_inner),
        );
    }
}

fn worker(
    jobs: &dyn RegionJobs,
    control: &BuildControl,
    opts: &BuildOptions,
    events: &(dyn Fn(&BuildEvent) + Sync),
) {
    loop {
        {
            let s = control.lock();
            if s.cancelled || !s.states.contains(&RegionState::Queued) {
                return;
            }
        }
        if !wait_for_space(jobs.dir(), control, opts, events) {
            return;
        }
        let index = {
            let mut s = control.lock();
            if s.cancelled {
                return;
            }
            match take_nearest(&mut s) {
                Some(index) => index,
                None => return,
            }
        };
        events(&BuildEvent::Started { index });
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| jobs.build(index)));
        let (state, event) = match result {
            Ok(Ok(path)) => (RegionState::Done, BuildEvent::Built { index, path }),
            Ok(Err(e)) => {
                let error = e.to_string();
                (
                    RegionState::Failed(error.clone()),
                    BuildEvent::Failed { index, error },
                )
            }
            Err(panic) => {
                let error = panic
                    .downcast_ref::<String>()
                    .cloned()
                    .or_else(|| panic.downcast_ref::<&str>().map(|s| (*s).to_owned()))
                    .unwrap_or_else(|| "region build panicked".to_owned());
                (
                    RegionState::Failed(error.clone()),
                    BuildEvent::Failed { index, error },
                )
            }
        };
        {
            let mut s = control.lock();
            let side = s.side;
            s.states[(index.1 * side + index.0) as usize] = state;
            s.demanded.remove(&index);
        }
        control.wake.notify_all();
        events(&event);
    }
}

/// One world directory in the cache, with its size.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CachedWorld {
    pub seed: String,
    /// The world key's first 16 hex digits (the directory name).
    pub key16: String,
    pub path: PathBuf,
    pub bytes: u64,
    /// Region files in its `regions/`.
    pub regions: usize,
}

/// Total size of every file under `dir`, and the latest modification time
/// among them.
fn tree_size(dir: &Path) -> std::io::Result<(u64, Option<std::time::SystemTime>)> {
    let mut bytes = 0;
    let mut newest = None;
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        let meta = entry.metadata()?;
        if meta.is_dir() {
            let (b, n) = tree_size(&entry.path())?;
            bytes += b;
            newest = newest.max(n);
        } else {
            bytes += meta.len();
            newest = newest.max(Some(meta.modified()?));
        }
    }
    Ok((bytes, newest))
}

fn sorted_dirs(dir: &Path) -> std::io::Result<Vec<PathBuf>> {
    let mut out = Vec::new();
    match std::fs::read_dir(dir) {
        Ok(entries) => {
            for entry in entries {
                let entry = entry?;
                if entry.file_type()?.is_dir() {
                    out.push(entry.path());
                }
            }
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(e),
    }
    out.sort();
    Ok(out)
}

fn name_of(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// Every world under `{out}/worlds/`, by seed then key, with its size and its
/// latest file modification time.
fn cached_worlds(out: &Path) -> std::io::Result<Vec<(CachedWorld, Option<std::time::SystemTime>)>> {
    let mut out_worlds = Vec::new();
    for seed in sorted_dirs(&out.join("worlds"))? {
        for path in sorted_dirs(&seed)? {
            let (bytes, newest) = tree_size(&path)?;
            let regions = match std::fs::read_dir(path.join("regions")) {
                Ok(entries) => entries
                    .filter_map(Result::ok)
                    .filter(|e| e.path().extension().is_some_and(|x| x == "tmap"))
                    .count(),
                Err(_) => 0,
            };
            out_worlds.push((
                CachedWorld {
                    seed: name_of(&seed),
                    key16: name_of(&path),
                    path,
                    bytes,
                    regions,
                },
                newest,
            ));
        }
    }
    Ok(out_worlds)
}

/// Every world cached under `{out}/worlds/`, by seed then key.
pub fn cache_size(out: &Path) -> std::io::Result<Vec<CachedWorld>> {
    Ok(cached_worlds(out)?.into_iter().map(|(w, _)| w).collect())
}

/// Removes every cached world but the newest of each seed (the one whose
/// files were written last) and returns the worlds removed.
pub fn prune_worlds(out: &Path) -> std::io::Result<Vec<CachedWorld>> {
    let worlds = cached_worlds(out)?;
    let mut removed = Vec::new();
    let mut i = 0;
    while i < worlds.len() {
        let seed = &worlds[i].0.seed;
        let end = i + worlds[i..]
            .iter()
            .take_while(|(w, _)| &w.seed == seed)
            .count();
        let keep = (i..end)
            .max_by_key(|&j| worlds[j].1)
            .expect("a seed directory listed here holds a world");
        for (j, (world, _)) in worlds.iter().enumerate().take(end).skip(i) {
            if j != keep {
                std::fs::remove_dir_all(&world.path)?;
                removed.push(world.clone());
            }
        }
        i = end;
    }
    Ok(removed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;

    /// The cut section (plan 02.6-08): the legacy rule leaves the world key
    /// as it was, any other rule moves it.
    #[test]
    fn the_legacy_cut_keeps_the_key_and_other_rules_move_it() {
        let legacy = WorldConfig::resolve(5, &Overrides::default()).expect("resolves");
        assert!(legacy.cut.is_legacy());
        let before = crate::stages::broad::broad_world_key_with_history(
            &legacy.spec,
            &legacy.map_bytes,
            &legacy.tectonics_bytes,
            &legacy.physical_bytes,
            None,
            &legacy.broad,
        );
        assert_eq!(legacy.key(), before);
        let mut spelled = Overrides::default();
        spelled.set("cut.rule", "legacy").expect("valid");
        let same = WorldConfig::resolve(5, &spelled).expect("resolves");
        assert_eq!(same.key(), before);
        let mut keys = vec![before];
        for rule in ["no_slice", "coast", "spread"] {
            let mut o = Overrides::default();
            o.set("cut.rule", rule).expect("valid");
            let c = WorldConfig::resolve(5, &o).expect("resolves");
            assert!(!keys.contains(&c.key()), "{rule}");
            keys.push(c.key());
        }
    }

    /// Plan 02.6-11 (DEC-P25-16): under the proportional history the coast
    /// cut, ranked breakup first, is the default; the world then has the key
    /// of the same world with `cut.rule=coast` spelled out. A rule named
    /// stays (`legacy` gives back today's cut and the key the proportional
    /// world had before), and legacy worlds keep today's cut.
    #[test]
    fn the_coast_cut_is_the_default_under_the_proportional_history() {
        use cut_rule::{CoastRank, CutRule};
        let mut prop = Overrides::default();
        prop.set("history.contact", "proportional").expect("valid");
        let c = WorldConfig::resolve(5, &prop).expect("resolves");
        assert_eq!(
            (c.cut.rule, c.cut.coast_rank),
            (CutRule::Coast, CoastRank::Breakup)
        );
        assert!(!c.cut.is_legacy());

        let mut spelled = prop.clone();
        spelled.set("cut.rule", "coast").expect("valid");
        let s = WorldConfig::resolve(5, &spelled).expect("resolves");
        assert_eq!(c.key(), s.key());
        assert_eq!(c.cut_bytes, s.cut_bytes);

        // A ranking set without a rule rides on the default rule.
        let mut ranked = prop.clone();
        ranked.set("cut.coast_rank", "land").expect("valid");
        let r = WorldConfig::resolve(5, &ranked).expect("resolves");
        assert_eq!(
            (r.cut.rule, r.cut.coast_rank),
            (CutRule::Coast, CoastRank::Land)
        );

        let mut back = prop.clone();
        back.set("cut.rule", "legacy").expect("valid");
        let b = WorldConfig::resolve(5, &back).expect("resolves");
        assert!(b.cut.is_legacy());
        assert_ne!(b.key(), c.key());
        let before = crate::stages::broad::broad_world_key_with_cut(
            &b.spec,
            &b.map_bytes,
            &b.tectonics_bytes,
            &b.physical_bytes,
            Some(&b.history_bytes[..]),
            None,
            &b.broad,
        );
        assert_eq!(b.key(), before);

        // Legacy history: the cut section's own default, today's cut.
        let legacy = WorldConfig::resolve(5, &Overrides::default()).expect("resolves");
        assert!(legacy.cut.is_legacy());
        let mut weld = Overrides::default();
        weld.set("history.terrane_weld_km2", "0").expect("valid");
        let w = WorldConfig::resolve(5, &weld).expect("resolves");
        assert!(w.cut.is_legacy());
    }

    /// Plan 02.6-11 (DEC-P25-16): under the proportional history inland seas
    /// take the open sea's margin with the floor at 2,000 m by default, and
    /// the world key moves with it; `seas.inland=legacy` gives back the
    /// key without the `broad_seas` stage, and legacy worlds keep today's
    /// drawing and key.
    #[test]
    fn the_inland_shelf_is_the_default_under_the_proportional_history() {
        let mut prop = Overrides::default();
        prop.set("history.contact", "proportional").expect("valid");
        let c = WorldConfig::resolve(5, &prop).expect("resolves");
        assert_eq!(c.broad.seas.inland_floor(), Some(seas::INLAND_FLOOR_M));
        assert!(!c.broad.seas_bytes.is_empty());

        let mut back = prop.clone();
        back.set("seas.inland", "legacy").expect("valid");
        let b = WorldConfig::resolve(5, &back).expect("resolves");
        assert_eq!(b.broad.seas.inland_floor(), None);
        assert!(b.broad.seas_bytes.is_empty());
        assert_ne!(b.key(), c.key());
        let without = crate::stages::broad::broad_world_key_with_cut(
            &b.spec,
            &b.map_bytes,
            &b.tectonics_bytes,
            &b.physical_bytes,
            Some(&b.history_bytes[..]),
            Some(&b.cut_bytes[..]),
            &b.broad,
        );
        assert_eq!(b.key(), without);

        let legacy = WorldConfig::resolve(5, &Overrides::default()).expect("resolves");
        assert!(legacy.broad.seas.is_legacy() && legacy.broad.seas_bytes.is_empty());
        let mut floor = Overrides::default();
        floor.set("seas.inland_floor_m", "100").expect("valid");
        assert!(WorldConfig::resolve(5, &floor).is_err());
    }

    /// Plan 02.7-05: only a sheet body moves the world key (the
    /// `broad_belts` stage); the residual and the kept uplift are never
    /// hashed. DEC-P25-23: under the proportional history the sheet body and
    /// the residual are the defaults, so the key is the one of
    /// `belts.body=sheet` spelled out; `belts.body=legacy` gives back the key
    /// without the stage. Legacy worlds keep the legacy body, the residual off
    /// and their key.
    #[test]
    fn only_a_sheet_body_moves_the_world_key() {
        use residual::Switch;
        let mut prop = Overrides::default();
        prop.set("history.contact", "proportional").expect("valid");
        let c = WorldConfig::resolve(5, &prop).expect("resolves");
        assert_eq!(c.broad.belts.body, belts::Body::Sheet);
        assert!(!c.broad.belts_bytes.is_empty());
        assert_eq!(c.broad.residual.collision, Switch::On);
        assert!(!c.broad.keep_uplift);

        let mut sheet = prop.clone();
        sheet.set("belts.body", "sheet").expect("valid");
        let s = WorldConfig::resolve(5, &sheet).expect("resolves");
        assert_eq!(s.broad.belts_bytes, c.broad.belts_bytes);
        assert_eq!(s.key(), c.key());

        let mut back = prop.clone();
        back.set("belts.body", "legacy").expect("valid");
        let b = WorldConfig::resolve(5, &back).expect("resolves");
        assert!(b.broad.belts.is_legacy() && b.broad.belts_bytes.is_empty());
        assert_ne!(b.key(), c.key());
        let without = crate::stages::broad::broad_world_key_with_cut(
            &b.spec,
            &b.map_bytes,
            &b.tectonics_bytes,
            &b.physical_bytes,
            Some(&b.history_bytes[..]),
            Some(&b.cut_bytes[..]),
            &b.broad,
        );
        assert_eq!(b.key(), without);
        // Another `belts` field set leaves the default body in force.
        let mut strength = prop.clone();
        strength.set("belts.strength", "0.25").expect("valid");
        let st = WorldConfig::resolve(5, &strength).expect("resolves");
        assert_eq!(st.key(), c.key());

        let mut off = prop.clone();
        off.set("uplift_residual.collision", "off").expect("valid");
        let mut r = WorldConfig::resolve(5, &off).expect("resolves");
        assert_eq!(r.broad.residual.collision, Switch::Off);
        r.keep_uplift(true);
        assert!(r.broad.keep_uplift);
        assert_eq!(r.key(), c.key());
        let mut fade = prop.clone();
        fade.set("uplift_residual.fade_myr", "15").expect("valid");
        let f = WorldConfig::resolve(5, &fade).expect("resolves");
        assert_eq!(f.broad.residual.collision, Switch::On);

        let mut legacy = WorldConfig::resolve(5, &Overrides::default()).expect("resolves");
        assert!(legacy.broad.belts.is_legacy() && legacy.broad.belts_bytes.is_empty());
        assert_eq!(legacy.broad.residual.collision, Switch::Off);
        legacy.keep_uplift(true);
        assert!(!legacy.broad.keep_uplift);
        let mut kinematic = Overrides::default();
        kinematic.set("physical.rules", "kinematic").expect("valid");
        let k = WorldConfig::resolve(5, &kinematic).expect("resolves");
        assert!(k.broad.belts.is_legacy() && k.broad.belts_bytes.is_empty());
        assert_eq!(k.broad.residual.collision, Switch::Off);
    }

    /// Plan 02.7-06: `relief.cap` is world-only; only `relief.cap = on` moves
    /// the world key (the `broad_relief_cap` stage) and the rest of the
    /// `relief` section still reaches the stage; the per-tile relief stage
    /// refuses the field. Plan 02.7-07 (DEC-P25-25): on by default under the
    /// proportional history, with the key of `relief.cap = on` spelled out;
    /// legacy and kinematic worlds keep it off and their keys.
    #[test]
    fn only_the_relief_cap_on_moves_the_world_key() {
        use crate::pipeline::Stage;
        let mut prop = Overrides::default();
        prop.set("history.contact", "proportional").expect("valid");
        let default = WorldConfig::resolve(5, &prop).expect("resolves");
        assert_eq!(default.broad.relief_cap.cap, relief_cap::Cap::On);

        let mut legacy = prop.clone();
        legacy.set("relief.cap", "legacy").expect("valid");
        let base = WorldConfig::resolve(5, &legacy).expect("resolves");
        assert!(base.broad.relief_cap.is_legacy() && base.broad.relief_cap_bytes.is_empty());
        legacy.set("relief.cap_knee_m", "900").expect("valid");
        let l = WorldConfig::resolve(5, &legacy).expect("resolves");
        assert!(l.broad.relief_cap_bytes.is_empty());
        assert_eq!(l.key(), base.key());

        let mut on = prop.clone();
        on.set("relief.cap", "on").expect("valid");
        let c = WorldConfig::resolve(5, &on).expect("resolves");
        assert_eq!(c.broad.relief_cap.cap, relief_cap::Cap::On);
        assert!(!c.broad.relief_cap_bytes.is_empty());
        assert_ne!(c.key(), base.key());
        // The proportional default is `relief.cap = on` spelled out.
        assert_eq!(default.key(), c.key());
        assert_eq!(default.broad.relief_cap_bytes, c.broad.relief_cap_bytes);
        // Another cap field keeps the default on.
        let mut knee = prop.clone();
        knee.set("relief.cap_knee_m", "900").expect("valid");
        let k = WorldConfig::resolve(5, &knee).expect("resolves");
        assert_eq!(k.broad.relief_cap.cap, relief_cap::Cap::On);
        assert_eq!(k.broad.relief_cap.cap_knee_m, 900.0);
        // Legacy and kinematic worlds keep the cap off and their keys.
        let plain = WorldConfig::resolve(5, &Overrides::default()).expect("resolves");
        assert!(plain.broad.relief_cap.is_legacy() && plain.broad.relief_cap_bytes.is_empty());
        let mut kinematic = Overrides::default();
        kinematic.set("physical.rules", "kinematic").expect("valid");
        let kin = WorldConfig::resolve(5, &kinematic).expect("resolves");
        assert!(kin.broad.relief_cap.is_legacy() && kin.broad.relief_cap_bytes.is_empty());
        // Only the cap's own bytes: the relief stage's section is unchanged.
        assert_eq!(c.broad.bytes, base.broad.bytes);

        // Another relief field beside the cap still reaches the stage.
        let mut both = on.clone();
        both.set("relief.noise_amplitude_m", "100").expect("valid");
        let b = WorldConfig::resolve(5, &both).expect("resolves");
        assert_eq!(b.broad.relief.noise_amplitude_m, 100.0);
        assert_eq!(b.broad.relief_cap_bytes, c.broad.relief_cap_bytes);

        let mut bad = on.clone();
        bad.set("relief.cap_knee_m", "2000").expect("valid");
        assert!(WorldConfig::resolve(5, &bad).is_err());
        // The per-tile stage refuses the world-only field.
        let section = serde_json::json!({ "cap": "on" });
        assert!(
            crate::stages::relief::Relief
                .resolve_params(Some(&section))
                .is_err()
        );
    }

    /// Plan 02.7-07: `rifts.floor` is world-only; only a non-legacy floor
    /// moves the world key (the `broad_rifts` stage), and a bad field is
    /// refused. Plan 02.7-08 (DEC-P25-26): `stretch` by default under the
    /// proportional history, with the key of `rifts.floor = stretch` spelled
    /// out; legacy and kinematic worlds keep it legacy and their keys. The
    /// shoulders are tested apart (on by default under the proportional
    /// history, DEC-P25-27), so this test names `rifts.shoulders = off`.
    #[test]
    fn only_the_stretched_rift_floor_moves_the_world_key() {
        let mut prop = Overrides::default();
        prop.set("history.contact", "proportional").expect("valid");
        prop.set("rifts.shoulders", "off").expect("valid");
        let default = WorldConfig::resolve(5, &prop).expect("resolves");
        assert_eq!(default.broad.rifts.floor, rifts::FloorRule::Stretch);
        let mut legacy = prop.clone();
        legacy.set("rifts.floor", "legacy").expect("valid");
        let base = WorldConfig::resolve(5, &legacy).expect("resolves");
        assert!(base.broad.rifts.is_legacy() && base.broad.rifts_bytes.is_empty());
        legacy.set("rifts.fill_myr", "30").expect("valid");
        assert_eq!(
            WorldConfig::resolve(5, &legacy).expect("resolves").key(),
            base.key()
        );
        let mut on = prop.clone();
        on.set("rifts.floor", "stretch").expect("valid");
        let s = WorldConfig::resolve(5, &on).expect("resolves");
        assert_eq!(s.broad.rifts.floor, rifts::FloorRule::Stretch);
        assert!(!s.broad.rifts_bytes.is_empty());
        assert_ne!(s.key(), base.key());
        assert_eq!(s.broad.bytes, base.broad.bytes);
        // The proportional default is `rifts.floor = stretch` spelled out,
        // and another rift field keeps it.
        assert_eq!(default.key(), s.key());
        assert_eq!(default.broad.rifts_bytes, s.broad.rifts_bytes);
        let mut fill_only = prop.clone();
        fill_only.set("rifts.fill_myr", "30").expect("valid");
        let f = WorldConfig::resolve(5, &fill_only).expect("resolves");
        assert_eq!(f.broad.rifts.floor, rifts::FloorRule::Stretch);
        assert_eq!(f.broad.rifts.fill_myr, 30.0);
        // Plan 02.7-08: shoulders named off are off; on, they move the key,
        // with or without the stretched floor.
        assert!(!default.broad.rifts.has_shoulders());
        let mut sh = prop.clone();
        sh.set("rifts.shoulders", "on").expect("valid");
        let with = WorldConfig::resolve(5, &sh).expect("resolves");
        assert!(with.broad.rifts.has_shoulders() && with.broad.rifts.stretches());
        assert_ne!(with.key(), default.key());
        let mut sh_legacy = legacy.clone();
        sh_legacy.set("rifts.shoulders", "on").expect("valid");
        let only = WorldConfig::resolve(5, &sh_legacy).expect("resolves");
        assert!(!only.broad.rifts.is_legacy() && !only.broad.rifts.stretches());
        assert!(!only.broad.rifts_bytes.is_empty());
        assert_ne!(only.key(), base.key());
        // Kinematic worlds keep the floor legacy.
        let mut kinematic = Overrides::default();
        kinematic.set("physical.rules", "kinematic").expect("valid");
        let kin = WorldConfig::resolve(5, &kinematic).expect("resolves");
        assert!(kin.broad.rifts.is_legacy() && kin.broad.rifts_bytes.is_empty());
        let mut fill = on.clone();
        fill.set("rifts.fill_myr", "30").expect("valid");
        assert_ne!(
            WorldConfig::resolve(5, &fill).expect("resolves").key(),
            s.key()
        );
        let mut bad = on.clone();
        bad.set("rifts.fill_myr", "0").expect("valid");
        assert!(WorldConfig::resolve(5, &bad).is_err());
        // Legacy worlds keep their key with the section left out.
        let plain = WorldConfig::resolve(5, &Overrides::default()).expect("resolves");
        assert!(plain.broad.rifts.is_legacy() && plain.broad.rifts_bytes.is_empty());
    }

    /// Plan 02.7 close-out (DEC-P25-27): `rifts.shoulders = on` is the
    /// default under the proportional history, with the key of
    /// `rifts.shoulders = on` spelled out (beside the stretched floor);
    /// `--set rifts.shoulders=off` gives back the flanks and key without
    /// them, another rift field keeps them, and legacy and kinematic worlds
    /// keep no shoulders and their keys.
    #[test]
    fn rift_shoulders_are_on_by_default_under_the_proportional_history_only() {
        let mut prop = Overrides::default();
        prop.set("history.contact", "proportional").expect("valid");
        let default = WorldConfig::resolve(5, &prop).expect("resolves");
        assert!(default.broad.rifts.has_shoulders() && default.broad.rifts.stretches());
        assert!(!default.broad.rifts_bytes.is_empty());
        // The default is `rifts.shoulders = on` spelled out.
        let mut on = prop.clone();
        on.set("rifts.shoulders", "on").expect("valid");
        let s = WorldConfig::resolve(5, &on).expect("resolves");
        assert_eq!(default.key(), s.key());
        assert_eq!(default.broad.rifts_bytes, s.broad.rifts_bytes);
        assert_eq!(default.broad.bytes, s.broad.bytes);
        // Named off: no shoulders, the key of plan 8's defaults (the
        // stretched floor alone).
        let mut off = prop.clone();
        off.set("rifts.shoulders", "off").expect("valid");
        let o = WorldConfig::resolve(5, &off).expect("resolves");
        assert!(!o.broad.rifts.has_shoulders() && o.broad.rifts.stretches());
        assert_ne!(o.key(), default.key());
        let mut floor_only = prop.clone();
        floor_only.set("rifts.floor", "stretch").expect("valid");
        floor_only.set("rifts.shoulders", "off").expect("valid");
        assert_eq!(
            WorldConfig::resolve(5, &floor_only)
                .expect("resolves")
                .key(),
            o.key()
        );
        // Another rift field keeps the shoulders on.
        let mut fill_only = prop.clone();
        fill_only.set("rifts.fill_myr", "30").expect("valid");
        let f = WorldConfig::resolve(5, &fill_only).expect("resolves");
        assert!(f.broad.rifts.has_shoulders() && f.broad.rifts.stretches());
        assert_eq!(f.broad.rifts.fill_myr, 30.0);
        // The floor named legacy keeps the shoulders' default (the two
        // fields default apart); both named off and legacy is plan 7's
        // legacy key with the section left out.
        let mut legacy_floor = prop.clone();
        legacy_floor.set("rifts.floor", "legacy").expect("valid");
        let lf = WorldConfig::resolve(5, &legacy_floor).expect("resolves");
        assert!(lf.broad.rifts.has_shoulders() && !lf.broad.rifts.stretches());
        legacy_floor.set("rifts.shoulders", "off").expect("valid");
        let both = WorldConfig::resolve(5, &legacy_floor).expect("resolves");
        assert!(both.broad.rifts.is_legacy() && both.broad.rifts_bytes.is_empty());
        // Legacy and kinematic worlds: no shoulders, the section left out of
        // the key.
        let plain = WorldConfig::resolve(5, &Overrides::default()).expect("resolves");
        assert!(!plain.broad.rifts.has_shoulders() && plain.broad.rifts_bytes.is_empty());
        let mut kinematic = Overrides::default();
        kinematic.set("physical.rules", "kinematic").expect("valid");
        let kin = WorldConfig::resolve(5, &kinematic).expect("resolves");
        assert!(!kin.broad.rifts.has_shoulders() && kin.broad.rifts_bytes.is_empty());
        assert!(kin.broad.rifts.is_legacy());
    }

    const SIDE: u32 = 4;

    /// A 4 x 4 grid whose builds return at once; one region is skipped, one
    /// fails, and the rest succeed.
    struct FakeJobs {
        dir: PathBuf,
        skipped: Option<(u32, u32)>,
        failing: Option<(u32, u32)>,
    }

    impl FakeJobs {
        fn new(name: &str) -> FakeJobs {
            let dir = std::env::temp_dir()
                .join(format!("tethys-builder-test-{}-{name}", std::process::id()));
            std::fs::create_dir_all(&dir).expect("test directory");
            FakeJobs {
                dir,
                skipped: None,
                failing: None,
            }
        }
    }

    impl Drop for FakeJobs {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }

    impl RegionJobs for FakeJobs {
        fn side(&self) -> u32 {
            SIDE
        }
        fn dir(&self) -> &Path {
            &self.dir
        }
        fn cached(&self, _index: (u32, u32)) -> bool {
            false
        }
        fn skipped(&self, index: (u32, u32)) -> bool {
            self.skipped == Some(index)
        }
        fn build(&self, index: (u32, u32)) -> Result<PathBuf, EngineError> {
            if self.failing == Some(index) {
                return Err(EngineError::Stage {
                    stage: "region",
                    message: "the fake build fails".to_owned(),
                });
            }
            Ok(self.dir.join(format!("{}-{}.tmap", index.0, index.1)))
        }
    }

    fn one_worker() -> BuildOptions {
        BuildOptions {
            workers: 1,
            min_free_bytes: 0,
            recheck: Duration::from_secs(10),
        }
    }

    /// The block at the centre of region `index`'s core.
    fn centre((x, z): (u32, u32)) -> (i64, i64) {
        assert_eq!(REGION_CORE_BLOCKS % 2, 0);
        (
            (2 * i64::from(x) + 1) * REGION_CORE_BLOCKS / 2,
            (2 * i64::from(z) + 1) * REGION_CORE_BLOCKS / 2,
        )
    }

    /// Every region of the grid in the order a builder should take it: the
    /// demanded ones first, then by distance (in regions) to the nearest of
    /// `foci`, row-major among equals.
    fn expected_order(foci: &[(u32, u32)], demanded: &[(u32, u32)]) -> Vec<(u32, u32)> {
        let mut all: Vec<(u32, u32)> = (0..SIDE * SIDE).map(|i| (i % SIDE, i / SIDE)).collect();
        all.sort_by_key(|&(x, z)| {
            let nearest = foci
                .iter()
                .map(|&(fx, fz)| {
                    (i64::from(x) - i64::from(fx)).pow(2) + (i64::from(z) - i64::from(fz)).pow(2)
                })
                .min()
                .expect("at least one focus");
            (!demanded.contains(&(x, z)), nearest)
        });
        all
    }

    /// The order a single worker builds `jobs` in after `steer` set up the
    /// control.
    fn build_order(jobs: &FakeJobs, control: &BuildControl) -> Vec<(u32, u32)> {
        let started = Mutex::new(Vec::new());
        let summary = build_regions(jobs, control, &one_worker(), &|event| {
            if let BuildEvent::Started { index } = event {
                started.lock().expect("started").push(*index);
            }
        })
        .expect("the build runs");
        assert!(summary.failed.is_empty(), "{:?}", summary.failed);
        started.into_inner().expect("started")
    }

    #[test]
    fn a_demanded_region_is_taken_before_nearer_ones() {
        let jobs = FakeJobs::new("demand");
        let control = BuildControl::new(centre((0, 0)));
        control.demand((3, 3));
        control.demand((2, 3));
        assert_eq!(
            build_order(&jobs, &control),
            expected_order(&[(0, 0)], &[(3, 3), (2, 3)])
        );
    }

    #[test]
    fn three_foci_order_the_grid_by_the_nearest_focus() {
        let jobs = FakeJobs::new("foci");
        let control = BuildControl::new(centre((0, 0)));
        let foci = [(0, 3), (3, 0), (2, 2)];
        control.set_foci(&foci.map(centre));
        assert_eq!(build_order(&jobs, &control), expected_order(&foci, &[]));
    }

    #[test]
    fn set_focus_is_set_foci_of_one() {
        let jobs = FakeJobs::new("one-focus");
        let control = BuildControl::new(centre((0, 0)));
        control.set_focus(centre((3, 1)));
        let by_focus = build_order(&jobs, &control);
        let other = BuildControl::new(centre((0, 0)));
        other.set_foci(&[centre((3, 1))]);
        assert_eq!(by_focus, build_order(&jobs, &other));
        assert_eq!(by_focus, expected_order(&[(3, 1)], &[]));
    }

    #[test]
    fn no_foci_keep_the_last_ones() {
        let jobs = FakeJobs::new("no-foci");
        let control = BuildControl::new(centre((0, 0)));
        control.set_foci(&[centre((3, 3))]);
        control.set_foci(&[]);
        assert_eq!(build_order(&jobs, &control), expected_order(&[(3, 3)], &[]));
    }

    #[test]
    fn wait_returns_each_regions_final_state() {
        let mut jobs = FakeJobs::new("wait");
        jobs.skipped = Some((1, 1));
        jobs.failing = Some((2, 2));
        let control = BuildControl::new(centre((0, 0)));
        let opts = BuildOptions {
            workers: 2,
            ..one_worker()
        };
        // The waiters start before the build does: they block while the
        // states are not initialised and are woken by its progress.
        let (done, skipped, failed) = std::thread::scope(|scope| {
            let done = scope.spawn(|| control.wait((0, 0)));
            let skipped = scope.spawn(|| control.wait((1, 1)));
            let failed = scope.spawn(|| control.wait((2, 2)));
            build_regions(&jobs, &control, &opts, &|_| {}).expect("the build runs");
            (
                done.join().expect("waiter"),
                skipped.join().expect("waiter"),
                failed.join().expect("waiter"),
            )
        });
        assert_eq!(done.expect("wait"), RegionState::Done);
        assert_eq!(skipped.expect("wait"), RegionState::Skipped);
        let RegionState::Failed(reason) = failed.expect("wait") else {
            panic!("a failing build must report Failed");
        };
        assert!(reason.contains("the fake build fails"), "{reason}");
    }

    #[test]
    fn wait_on_a_region_off_the_grid_is_an_error() {
        let jobs = FakeJobs::new("off-grid");
        let control = BuildControl::new(centre((0, 0)));
        build_regions(&jobs, &control, &one_worker(), &|_| {}).expect("the build runs");
        let Err(e) = control.wait((SIDE, 0)) else {
            panic!("a region off the grid never gets built");
        };
        assert!(e.to_string().contains("4,0"), "{e}");
    }

    #[test]
    fn cancel_wakes_a_waiter_on_a_queued_region_with_an_error() {
        let jobs = FakeJobs::new("cancel");
        let control = BuildControl::new(centre((0, 0)));
        let (before, after) = std::thread::scope(|scope| {
            let before = scope.spawn(|| control.wait((2, 1)));
            control.cancel();
            let summary =
                build_regions(&jobs, &control, &one_worker(), &|_| {}).expect("the build runs");
            assert!(summary.cancelled);
            (before.join().expect("waiter"), control.wait((3, 3)))
        });
        for result in [before, after] {
            let Err(e) = result else {
                panic!("a cancelled build never builds a queued region");
            };
            assert!(e.to_string().contains("cancel"), "{e}");
        }
    }

    #[test]
    fn fail_wakes_a_waiter_before_the_states_exist() {
        let control = BuildControl::new(centre((0, 0)));
        let result = std::thread::scope(|scope| {
            let waiter = scope.spawn(|| control.wait((1, 2)));
            control.fail("the builder could not start");
            waiter.join().expect("waiter")
        });
        let Err(e) = result else {
            panic!("a failed builder never builds the region");
        };
        assert!(e.to_string().contains("could not start"), "{e}");
    }

    #[cfg(unix)]
    #[test]
    fn paused_reports_the_low_disk_pause() {
        let jobs = FakeJobs::new("paused");
        let control = BuildControl::new(centre((0, 0)));
        assert!(!control.paused());
        let opts = BuildOptions {
            workers: 1,
            // No disk has this much free space.
            min_free_bytes: u64::MAX,
            recheck: Duration::from_secs(10),
        };
        let (tx, rx) = mpsc::channel();
        let tx = Mutex::new(tx);
        let seen = std::thread::scope(|scope| {
            scope.spawn(|| {
                build_regions(&jobs, &control, &opts, &|event| {
                    if matches!(event, BuildEvent::Paused { .. }) {
                        tx.lock().expect("sender").send(()).expect("receiver");
                    }
                })
                .expect("the build runs");
            });
            rx.recv().expect("the builder pauses");
            let seen = control.paused();
            control.cancel();
            seen
        });
        assert!(seen, "the builder paused but paused() says it did not");
        assert!(!control.states().contains(&RegionState::Done));
    }

    #[test]
    fn a_selection_off_the_region_grid_is_refused() {
        assert!(check_in_grid(&[], 8).is_ok());
        assert!(check_in_grid(&[(0, 0), (7, 7)], 8).is_ok());
        let Err(EngineError::Param(e)) = check_in_grid(&[(1, 1), (12, 3)], 8) else {
            panic!("an index past the grid must be refused");
        };
        assert_eq!(e.field, "only");
        assert!(e.message.contains("12,3"), "{}", e.message);
        assert!(check_in_grid(&[(3, 8)], 8).is_err());
    }

    fn at(stage: Stage, done: u64, total: u64) -> u32 {
        Progress { stage, done, total }.percent()
    }

    #[test]
    fn progress_percent_follows_the_stage_bands() {
        assert_eq!(at(Stage::Tectonics, 0, 10), 0);
        assert_eq!(at(Stage::Tectonics, 5, 10), 45);
        assert_eq!(at(Stage::Tectonics, 10, 10), 90);
        assert_eq!(at(Stage::Cut, 0, 1), 90);
        assert_eq!(at(Stage::Cut, 1, 1), 91);
        assert_eq!(at(Stage::Broad, 1, 1), 98);
        assert_eq!(at(Stage::BroadFiles, 1, 1), 99);
        assert_eq!(at(Stage::HistoryFiles, 1, 1), 100);
        assert_eq!(at(Stage::Reading, 3, 4), 75);
        assert_eq!(at(Stage::Spawn, 0, 0), 100);
    }

    #[test]
    fn progress_percent_never_passes_100() {
        assert_eq!(at(Stage::Reading, 9, 4), 100);
        assert_eq!(at(Stage::HistoryFiles, 7, 1), 100);
        assert_eq!(at(Stage::Tectonics, u64::MAX, 1), 90);
        assert_eq!(at(Stage::Tectonics, 0, 0), 90);
    }

    #[test]
    fn the_creation_stages_run_in_one_rising_scale() {
        let order = [
            (Stage::Tectonics, 10),
            (Stage::Cut, 1),
            (Stage::Broad, 1),
            (Stage::BroadFiles, 1),
            (Stage::HistoryFiles, 1),
        ];
        let mut last = 0;
        for (stage, total) in order {
            for done in 0..=total {
                let p = at(stage, done, total);
                assert!(
                    p >= last,
                    "{stage:?} {done}/{total} fell from {last} to {p}"
                );
                last = p;
            }
        }
        assert_eq!(last, 100);
    }

    #[test]
    fn stage_codes_are_the_ids_the_mod_maps() {
        let codes: Vec<u32> = [
            Stage::Reading,
            Stage::Tectonics,
            Stage::Cut,
            Stage::Broad,
            Stage::BroadFiles,
            Stage::HistoryFiles,
            Stage::Spawn,
        ]
        .iter()
        .map(|s| s.code())
        .collect();
        assert_eq!(codes, [1, 2, 3, 4, 5, 6, 7]);
    }
}
