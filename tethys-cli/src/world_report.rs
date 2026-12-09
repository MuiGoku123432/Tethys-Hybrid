//! `tethys report --world` and `tethys check-determinism --world`: the world
//! numbers with their filters, and the region build-order check.

use std::collections::BTreeMap;
use std::path::Path;
use std::process::ExitCode;
use std::sync::Mutex;
use std::time::Instant;

use tethys_engine::determinism::check_world_determinism;
use tethys_engine::params::{COARSE_CELL_BLOCKS, WORLD_METRES_PER_BLOCK};
use tethys_engine::report::breathe::PairMix;
use tethys_engine::report::breathe::{
    AfterContactStats, BELT_MIN_CELLS, BELT_PLACED_M, BREAKUP_LARGEST_SHARE,
    BREAKUP_MIN_CONTINENTS, BreatheReport, CONSUMER_LIST, CoastBelts, Consumption,
    FIRM_GUARD_SHARE, FULLY_CONSUMED_LEFT, HIGH_M, MICRO_KM2, MOSTLY_CONSUMED, MOTION_BAND_MM_YR,
    MOTION_BAR_SHARE, ONSET_BIN_MYR, ONSET_DISTANCE_EDGES, OPEN_COAST_BAND_KM, OPEN_SEA_KM,
    SEAM_RING_EDGES, SPEED_BAND_MM_YR, STALL_BAR_AT_MYR, SUTURE_NEAR_KM, SpeedWindow, TAIL_KM,
    TAIL_LIST, TERRANE_LARGE_KM2, stall_bars,
};
use tethys_engine::report::uplift;
use tethys_engine::report::world::CONTINENT_KM2;
use tethys_engine::report::world::{
    BeltHeights, CHAIN_MIN_KM, CHAIN_MIN_VOLCANOES, GRID_COAST_BAND_M, HEADROOM_BELT_MIN_M,
    HEADROOM_EDGES_M, HYPSOMETRY_EDGES_M, LEVEL_UPLAND_HALF_WINDOW_M, LEVEL_UPLAND_HEIGHTS_M,
    LEVEL_UPLAND_RELIEF_M, PLATEAU_STRENGTH_MIN, PLATEAU_TOP_STRENGTH, RANGE_HEADLINE_M,
    RANGE_MIN_ELONGATION, RANGE_MIN_KM2, RANGE_MIN_LENGTH_KM, SEA_LEVEL_M, SEAM_FACTOR,
    SEAM_SLACK_M, SLOW_PLATE_MM_YR, SWAP_MAX_M, SWAP_MEAN_M, SWAP_WINDOW_M, SWELL_MIN_M, Upland,
    WorldReport, world_report,
};
use tethys_engine::report::{blocks, interiors, islands, passes};
use tethys_engine::stages::tectonics::history::{
    AFTER_CONTACT_WINDOW_MYR, EventKind, FIRM_CONTACT_KM, FIRM_CONTACT_SHARE, LATE_TRAVEL_KM,
    LENGTH_MIN_STEP_CELLS, NEAR_CONTACT_KM, OVERLAP_BALANCE_TOLERANCE, RECENT_MOTION_MYR,
    RETRO_ARC_CODE, ROOM_RADIUS_KM, STALLED_MIN_NOMINAL_MM_YR, STALLED_WALL_SCALE, StallSplit,
    TERRANE_SUTURE_M, THICKEN_CAP_M, THICKEN_RADIUS_KM, THICKEN_WIDENINGS, Weld, WeldKind,
};
use tethys_engine::stages::tectonics::late::{
    CENTRES_APART, MIX_MM_YR, MIX_TARGET, SLIDE_DEG, STILL_MM_YR,
};
use tethys_engine::stages::tectonics::{Contact, ContactMeasure, Late, OverlapRule};
use tethys_engine::world;
use tethys_render as render;

use crate::{OverrideArgs, ReportArgs, build_options, build_overrides, set_threads};

pub(crate) const GIB: f64 = (1u64 << 30) as f64;
const MIB: f64 = (1u64 << 20) as f64;
/// Each region's start and, once built, its build time in seconds.
type RegionTimes = BTreeMap<(u32, u32), (Instant, Option<f64>)>;
/// The most swells the report lists, largest first.
const MAX_SWELL_LINES: usize = 8;

fn memory() -> String {
    world::peak_memory_bytes().map_or_else(
        || "not measured on this platform".to_owned(),
        |b| format!("{:.2} GiB", b as f64 / GIB),
    )
}

/// Prints the pauses, resumes and failures of a build.
pub(crate) fn print_event(e: &world::BuildEvent) {
    match e {
        world::BuildEvent::Paused { free, need } => println!(
            "paused: {:.1} GiB free on the cache's disk, below {:.1} GiB; waiting for space",
            *free as f64 / GIB,
            *need as f64 / GIB
        ),
        world::BuildEvent::Resumed { free } => {
            println!("resumed: {:.1} GiB free", *free as f64 / GIB);
        }
        world::BuildEvent::SpaceUnknown { reason } => println!("free space not checked: {reason}"),
        world::BuildEvent::Failed { index, error } => {
            println!("region ({}, {}) failed: {error}", index.0, index.1);
        }
        world::BuildEvent::Started { .. } | world::BuildEvent::Built { .. } => {}
    }
}

/// `tethys report --world`: creates the world, builds its regions, prints
/// the report; fails when a region fails.
pub fn run(args: &ReportArgs) -> ExitCode {
    match report(args) {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(message) => {
            eprintln!("error: {message}");
            ExitCode::FAILURE
        }
    }
}

fn report(args: &ReportArgs) -> Result<bool, String> {
    set_threads(0, 1);
    let overrides = build_overrides(&args.overrides)?;
    let mut config =
        world::WorldConfig::resolve(args.seed, &overrides).map_err(|e| e.to_string())?;
    // Plan 02.7-05: the uplift sidecar is written only when asked.
    config.keep_uplift(args.keep_uplift || args.uplift_out.is_some() || args.preview_out.is_some());
    if let Some(note) = config.spec.geometry.correction() {
        eprintln!("note: {note}");
    }
    let started = Instant::now();
    let world = world::create_world(&args.out, config).map_err(|e| e.to_string())?;
    let created = started.elapsed().as_secs_f64();
    let side = world.config.spec.geometry.regions_per_side();
    let cb = world.config.spec.geometry.broad_cell_blocks;
    println!(
        "world seed {}: {} blocks playable in a {}-block wrapped domain, {side} regions a side, \
         broad cell {cb} blocks; cache {}",
        args.seed,
        world.config.spec.geometry.playable_blocks,
        world.config.spec.geometry.domain_blocks,
        world.dirs.root.display()
    );
    println!(
        "creation: {created:.1} s (world history, cut, broad pass and its files); peak memory {}",
        memory()
    );

    set_threads(0, args.workers);
    // Plan 02.8-02: the playable grid the pass, front and dome lines read, and
    // the block sample regions (built only with --blocks-out).
    let started = Instant::now();
    let grid = passes::playable_grid(&world);
    let samples = {
        let land: Vec<bool> = grid.height.iter().map(|&h| h > 0.0).collect();
        blocks::sample_regions(&world, &land, &grid.setting, grid.n, blocks::SAMPLE_REGIONS)
    };
    let grid_s = started.elapsed().as_secs_f64();
    let mut selected = args.only.clone();
    if args.blocks_out.is_some() {
        for s in &samples {
            if !selected.contains(&s.index) {
                selected.push(s.index);
            }
        }
    }
    let centre = world.config.spec.geometry.playable_blocks / 2;
    let control = world::BuildControl::new((centre, centre));
    let opts = build_options(args.workers, args.min_free_gb);
    let all = world::WorldRegions::new(&world);
    world::check_in_grid(&selected, world.config.spec.geometry.regions_per_side())
        .map_err(|e| format!("--only: {e}"))?;
    let only = world::OnlyRegions::new(&all, &selected);
    let jobs: &dyn world::RegionJobs = if selected.is_empty() { &all } else { &only };
    // Each region's build time, from its start and built events.
    let times: Mutex<RegionTimes> = Mutex::new(BTreeMap::new());
    let events = |e: &world::BuildEvent| {
        match e {
            world::BuildEvent::Started { index } => {
                times
                    .lock()
                    .expect("region times")
                    .insert(*index, (Instant::now(), None));
            }
            world::BuildEvent::Built { index, .. } => {
                if let Some(t) = times.lock().expect("region times").get_mut(index) {
                    t.1 = Some(t.0.elapsed().as_secs_f64());
                }
            }
            _ => {}
        }
        print_event(e);
    };
    let started = Instant::now();
    let summary =
        world::build_regions(jobs, &control, &opts, &events).map_err(|e| e.to_string())?;
    let built_in = started.elapsed().as_secs_f64();
    let times = times.into_inner().expect("region times");
    let shade =
        |h: &[f32], w: usize, hh: usize, m: f64| render::hillshade(h, w as u32, hh as u32, m);
    let r = world_report(&world, &shade).map_err(|e| e.to_string())?;
    let selection = if selected.is_empty() {
        String::new()
    } else {
        format!(" ({} selected)", selected.len())
    };
    println!(
        "regions: {}{selection}: {} built in {built_in:.1} s on {} workers, {} cached, {} failed; \
         {} ocean-only ({:.1} %); peak memory {}",
        side * side,
        summary.built,
        args.workers,
        summary.cached,
        summary.failed.len(),
        r.ocean_only,
        100.0 * r.ocean_only as f64 / f64::from(side * side),
        memory()
    );
    print_report(&r);
    print_measures(&world, &grid, samples, &times, grid_s, args)?;
    drop(grid);
    if let Some(budget) = uplift::uplift_budget(&world) {
        print_uplift(&budget, uplift::broad_cell_km(&world));
    }
    if let Some(dir) = &args.uplift_out {
        crate::uplift_out::write(&world, dir)?;
    }
    if let Some(dir) = &args.body_out {
        crate::body_out::write(&world, args.seed, dir)?;
    }
    if let Some(dir) = &args.rifts_out {
        crate::rifts_out::write(&world, args.seed, dir)?;
    }
    if let Some(dir) = &args.preview_out {
        crate::preview_out::write(
            &world,
            &overrides,
            dir,
            crate::preview_out::Runs {
                what_ifs: args.preview_what_ifs,
                intervals: &args.preview_intervals,
                compare_pins: args.preview_compare_pins,
                residual: args.preview_residual,
                drainage: args.preview_drainage,
                variants: &args.height_variant,
            },
            args.workers,
        )?;
    }
    if let Some(dir) = &args.breathe_out {
        let sea_land = tethys_engine::stages::broad::domain_land_above_sea(
            &world.history,
            &world.config.broad.crust,
        )
        .ok_or("the world domain is not 2-3-5 smooth")?;
        crate::breathe_out::write(&world, &sea_land, dir)?;
    }
    Ok(summary.failed.is_empty())
}

/// Plan 02.7-01's uplift budget lines: land at rate 0, then rate, erodibility
/// and U/K by setting, then the creep at every present collision.
fn print_uplift(b: &uplift::UpliftBudget, cell_km: f64) {
    let land = b.land_cells.max(1) as f64;
    let pct = |k: usize| 100.0 * k as f64 / land;
    let over = format!(
        "the active epoch of the kept uplift_rate (uplift_epochs sidecar), on land (broad height \
         above 0 m) over the playable square at the {:.0} m broad cell",
        cell_km * 1000.0
    );
    println!(
        "uplift budget: land at rate 0: {:.1} %, under 5 m/Myr: {:.1} % (subsiding included) of \
         {:.0} km2 [{over}]",
        pct(b.at_zero),
        pct(b.under_5),
        b.land_cells as f64 * cell_km * cell_km
    );
    let setting_rule = format!(
        "setting from the coarse history cell under the broad cell's centre: collision = \
         collision or accreted-terrane code, arc = arc or retro-arc code, each a relict belt \
         once its orogeny age exceeds {:.0} Myr; rift and strike-slip codes at any age; no code \
         = craton or platform",
        uplift::RELICT_AGE_MYR
    );
    let rows = std::iter::once(("all land", &b.all))
        .chain(uplift::SETTINGS.iter().copied().zip(&b.settings));
    for (name, s) in rows.clone() {
        let n = s.cells.max(1) as f64;
        let bins: Vec<String> = uplift::RATE_BINS
            .iter()
            .zip(s.bins)
            .map(|(bin, k)| format!("{bin} {:.1} %", 100.0 * k as f64 / n))
            .collect();
        println!(
            "uplift rate, {name}: {:.1} % of land; p10/p50/p90 {:.0}/{:.0}/{:.0} m/Myr; {} [{over}; \
             bins in m/Myr, lower edge included, share of the setting's land; {setting_rule}]",
            pct(s.cells),
            s.rate[0],
            s.rate[1],
            s.rate[2],
            bins.join(", ")
        );
    }
    for (name, s) in rows.clone() {
        println!(
            "erodibility, {name}: p10/p50/p90 {:.2}/{:.2}/{:.2} [the kept erodibility (K \
             multiplier, 0.1-10) of the same cells; {setting_rule}]",
            s.erodibility[0], s.erodibility[1], s.erodibility[2]
        );
    }
    for (name, s) in rows {
        let relief = |uk: f32| f64::from(uk) / uplift::ACTIVE_CENTRE_M_MYR;
        let decades = |uk: f32| {
            let r = relief(uk);
            if r > 0.0 {
                format!("{:+.1}", r.log10())
            } else {
                "n/a".to_owned()
            }
        };
        println!(
            "U/K, {name}: p10/p50/p90 {:.0}/{:.0}/{:.0} m/Myr; river relief at n = 1 against the \
             active class: p50 {:.3} ({} decades), p90 {:.3} ({} decades) [cell by cell rate over \
             erodibility; relief at n = 1 goes as U/K, against an active belt of plain rock at the \
             class centre, {:.0} m/Myr over K 1; {setting_rule}]",
            s.u_over_k[0],
            s.u_over_k[1],
            s.u_over_k[2],
            relief(s.u_over_k[1]),
            decades(s.u_over_k[1]),
            relief(s.u_over_k[2]),
            decades(s.u_over_k[2]),
            uplift::ACTIVE_CENTRE_M_MYR
        );
    }
    let class = |rate: f64| uplift::RATE_BINS[uplift::rate_bin(rate as f32)];
    for belt in &b.belts {
        let proposed = belt.proposed_mm_yr();
        println!(
            "creep belt {} (plates {}-{}): in contact {:.0} Myr, {}; closing {:.1} mm/yr \
             nominal x {:.3} realised = {:.2} mm/yr; belt {:.0} km wide, {} land cells; today's \
             rule p50/p90 {:.0}/{:.0} m/Myr ({} at p50); creep-fed {:.0} m/Myr ({}); proposed \
             residual {:.1} mm/yr -> {:.0} m/Myr ({}) [collision episode in contact on the \
             history's last step; nominal = mean positive present closing_rate over the pair's \
             boundary cells as drawn; realised = the mean of the two plates' realised over nominal \
             speed in the last motion window; width = twice the uplift rules' band half-width of \
             the episode (broad band_widths); rule = the kept rate on the belt's land (coarse \
             cells with the collision code and the episode's id); fed = closing x {:.0} km crust / width (flux steady state); proposed = \
             the larger of the realised closing and nominal x ({:.2} + {:.2} exp(-t / {:.0} Myr))]",
            belt.event,
            belt.plates.0,
            belt.plates.1,
            belt.contact_myr,
            if belt.firm { "firm" } else { "not firm" },
            belt.nominal_mm_yr,
            belt.realised_share,
            belt.closing_mm_yr(),
            belt.width_km,
            belt.land_cells,
            belt.rule_m_myr[0],
            belt.rule_m_myr[1],
            class(f64::from(belt.rule_m_myr[0])),
            belt.fed_m_myr(),
            class(belt.fed_m_myr()),
            proposed,
            belt.fed_by(proposed),
            class(belt.fed_by(proposed)),
            uplift::FED_CRUST_KM,
            uplift::RESIDUAL_OLD,
            uplift::RESIDUAL_YOUNG - uplift::RESIDUAL_OLD,
            uplift::RESIDUAL_FADE_MYR
        );
    }
    let active = |rate: f64| rate >= 1000.0;
    let on_land: Vec<_> = b.belts.iter().filter(|belt| belt.land_cells > 0).collect();
    println!(
        "creep at collisions: {} present collision belts ({} with land in the square); active \
         at p50 by today's rule {}, by the creep-fed rate {}, by the proposed residual {} [belts \
         with land in the square only; active = 1,000 m/Myr or more; see the creep belt lines]",
        b.belts.len(),
        on_land.len(),
        on_land
            .iter()
            .filter(|belt| active(f64::from(belt.rule_m_myr[0])))
            .count(),
        on_land
            .iter()
            .filter(|belt| active(belt.fed_m_myr()))
            .count(),
        on_land
            .iter()
            .filter(|belt| active(belt.fed_by(belt.proposed_mm_yr())))
            .count()
    );
}

fn print_report(r: &WorldReport) {
    let cell_m = r.broad_cell_blocks as f64 * WORLD_METRES_PER_BLOCK;
    let over =
        format!("over the playable square at the {cell_m:.0} m broad cell, border band included");
    println!(
        "land share: {:.1} % [broad height above 0 m {over}]",
        100.0 * r.land_share
    );
    println!(
        "continents: {} [landmasses of broad height above 0 m, 4-connected, at least {:.0} km2; \
         across: the longer side of the bounding box]",
        r.census.continents.len(),
        CONTINENT_KM2
    );
    for (i, c) in r.census.continents.iter().enumerate() {
        println!(
            "continent {}: {:.0} km2, {} blocks across",
            i + 1,
            c.area_km2,
            c.across_blocks
        );
    }
    let i = &r.census.islands;
    println!(
        "islands: {}: arc {}, hotspot {}, sliver {}, shelf {}, other {} [landmasses under {:.0} \
         km2 at the broad cell; arc or hotspot: that kind of volcano's centre stands on it, arc \
         first; sliver: mostly continental crust on a plate a microcontinent rift tore off; \
         shelf: mostly continental crust on any other plate; other: oceanic crust with no \
         volcano]",
        i.total(),
        i.arc,
        i.hotspot,
        i.sliver,
        i.shelf,
        i.other,
        CONTINENT_KM2
    );
    print_landmasses(r, &over);
    let band_label = |k: usize| match k {
        0 => format!("below {} m", HYPSOMETRY_EDGES_M[0]),
        k if k == HYPSOMETRY_EDGES_M.len() => {
            format!("above {} m", HYPSOMETRY_EDGES_M[k - 1])
        }
        k => format!("{}..{} m", HYPSOMETRY_EDGES_M[k - 1], HYPSOMETRY_EDGES_M[k]),
    };
    let bands: Vec<String> = r
        .hypsometry
        .iter()
        .enumerate()
        .map(|(k, share)| format!("{} {:.1} %", band_label(k), 100.0 * share))
        .collect();
    println!(
        "hypsometry: {} [share of broad cells by height {over}]",
        bands.join(", ")
    );
    // An empty `sum` of f64 is -0.0, which would print as "-0".
    let total =
        |uplands: &[Upland], of: fn(&Upland) -> f64| uplands.iter().fold(0.0, |t, u| t + of(u));
    for s in &r.ranges {
        println!(
            "ranges at {} m: {}, total {:.0} km, longest {:.0} km, area {:.0} km2; massifs {}, \
             area {:.0} km2 [components of broad height at or above {} m {over}, 4-connected, at \
             least {RANGE_MIN_KM2:.0} km2; range: principal-axis length at least \
             {RANGE_MIN_LENGTH_KM:.0} km and length over mean width at least \
             {RANGE_MIN_ELONGATION}; else massif]",
            s.threshold_m,
            s.ranges.len(),
            total(&s.ranges, |u| u.length_km),
            s.ranges.first().map_or(0.0, |u| u.length_km),
            total(&s.ranges, |u| u.area_km2),
            s.massifs.len(),
            total(&s.massifs, |u| u.area_km2),
            s.threshold_m,
        );
    }
    if let Some(headline) = r.ranges.iter().find(|s| s.threshold_m == RANGE_HEADLINE_M) {
        for k in 0..r.census.continents.len() {
            let on = |u: &&Upland| u.continent == Some(k);
            let ranges: Vec<&Upland> = headline.ranges.iter().filter(on).collect();
            let massifs = headline.massifs.iter().filter(on).count();
            if ranges.is_empty() && massifs == 0 {
                continue;
            }
            println!(
                "continent {} ranges at {RANGE_HEADLINE_M} m: {}, total {:.0} km, longest {:.0} km; \
                 massifs {massifs}",
                k + 1,
                ranges.len(),
                ranges.iter().fold(0.0, |t, u| t + u.length_km),
                ranges.first().map_or(0.0, |u| u.length_km),
            );
        }
        let by_setting: Vec<String> = [
            EventKind::Collision,
            EventKind::Subduction,
            EventKind::Rift,
            EventKind::Transform,
            EventKind::Accretion,
        ]
        .iter()
        .map(|kind| (kind.as_str(), kind.code()))
        .chain([("retro-arc", RETRO_ARC_CODE), ("none", 0)])
        .map(|(name, code)| {
            format!(
                "{name} {:.1} %",
                100.0 * headline.by_setting[usize::from(code)]
            )
        })
        .collect();
        println!(
            "upland by last setting at {RANGE_HEADLINE_M} m: {} [share of broad cells at or above \
             {RANGE_HEADLINE_M} m by the orogeny type of the {:.1} km history cell under each \
             cell's centre (history orogeny_type, last episode)]",
            by_setting.join(", "),
            COARSE_CELL_BLOCKS as f64 * WORLD_METRES_PER_BLOCK / 1000.0
        );
    }
    let [none, shortening, neutral, extending] = r.regime_km2;
    println!(
        "upper-plate regime on continental crust: shortening {shortening:.0} km2, neutral \
         {neutral:.0} km2, extending {extending:.0} km2, none {none:.0} km2 [continental broad \
         cells of the playable square at the broad cell by the present upper-plate regime of the \
         {:.1} km history cell under each cell's centre (nearest subduction front within reach; \
         none beyond it)]",
        COARSE_CELL_BLOCKS as f64 * WORLD_METRES_PER_BLOCK / 1000.0
    );
    let cell_km = COARSE_CELL_BLOCKS as f64 * WORLD_METRES_PER_BLOCK / 1000.0;
    match r.regime_cause_km {
        Some([[su, sr], [nu, nr], [eu, er]]) => println!(
            "regime cause: shortening {su:.0} km upper-plate / {sr:.0} km rollback, neutral \
             {nu:.0} km upper-plate / {nr:.0} km rollback, extending {eu:.0} km upper-plate / \
             {er:.0} km rollback [present trench front cells by upper-plate regime and by the \
             larger of the two terms of R: upper-plate velocity (v_up + 0.5 v_sub) or slab \
             rollback; {cell_km:.1} km per front cell]"
        ),
        None => println!("regime cause: off [physical.rules = kinematic]"),
    }
    match r.dip_arc {
        Some([d10, d50, d90, a10, a50, a90]) => println!(
            "slab dip: p10 {d10:.0} deg, p50 {d50:.0} deg, p90 {d90:.0} deg; arc distance p10 \
             {a10:.0} km, p50 {a50:.0} km, p90 {a90:.0} km [present trench front cells; arc \
             distance = arc_scale x slab depth under the arc / tan(dip)]"
        ),
        None => println!("slab dip: off [physical.rules = kinematic]"),
    }
    match r.dynamic_topography_m {
        Some([min, p1, p99, max]) => println!(
            "dynamic topography: min {min:.0} m, p1 {p1:.0} m, p99 {p99:+.0} m, max {max:+.0} m \
             [air-loaded mantle dynamic topography on the {:.1} km history cells of the whole \
             wrapped domain]",
            COARSE_CELL_BLOCKS as f64 * WORLD_METRES_PER_BLOCK / 1000.0
        ),
        None => println!("dynamic topography: off [physical.rules = kinematic]"),
    }
    match r.uplift {
        Some([p1, p99, positive_p99, age_p50, age_p90]) => println!(
            "uplift rate: p1 {p1:.0} m/Myr, p99 {p99:+.0} m/Myr, positive p99 {positive_p99:.0} \
             m/Myr; uplift age p50 {age_p50:.0} Myr, p90 {age_p90:.0} Myr [dynamic topography \
             difference between snapshot solves over 20 Myr; age = consecutive snapshots at or \
             above +100 m; {:.1} km history cells]",
            COARSE_CELL_BLOCKS as f64 * WORLD_METRES_PER_BLOCK / 1000.0
        ),
        None => println!("uplift rate: off [physical.rules = kinematic]"),
    }
    match r.tracks {
        Some([count, points, oldest_myr, deepest_m]) => println!(
            "hotspot tracks: {count:.0} on continental crust, {points:.0} points, oldest \
             {oldest_myr:.0} Myr, deepest sink {deepest_m:.0} m [hotspot volcanoes on cells with \
             continental fraction at least 0.5, grouped by plume; recorded for the deferred \
             volcanic landforms, drawn by nothing]"
        ),
        None => println!("hotspot tracks: off [physical.rules = kinematic]"),
    }
    let plumes = &r.plumes;
    println!(
        "plumes: {}, born {:.0}-{:.0} Myr, flux {:.0}-{:.0} kg/s, {} hotspot volcanoes, {} over \
         plates moving under {SLOW_PLATE_MM_YR:.0} mm/yr [plumes born at upwelling maxima of \
         band-passed slab-only solves during the history; hashed world-fixed plumes when \
         physical.rules = kinematic; a realised plate speed under that gives a round, wider head]",
        plumes.count,
        plumes.born_myr.0,
        plumes.born_myr.1,
        plumes.flux_kg_s.0,
        plumes.flux_kg_s.1,
        plumes.hotspot_volcanoes,
        plumes.slow_plate
    );
    let (stalled, plates) = r.stalled_plates;
    let rule = contact_rule(r.breathe.history.contact);
    println!(
        "stalled plates: {stalled} of {plates} [plates owning cells at the end of the history \
         whose nominal speed is at least {STALLED_MIN_NOMINAL_MM_YR:.0} mm/yr and that {rule} \
         let move under {:.0} % of their step on average over the last \
         {RECENT_MOTION_MYR:.0} Myr; plume heads read the realised motion]",
        100.0 * STALLED_WALL_SCALE
    );
    let timeline: Vec<String> = r
        .stall_timeline
        .iter()
        .map(|(t, share)| format!("{t:.0} Myr {:.0} %", 100.0 * share))
        .collect();
    println!(
        "stalled plates over time: {} [share of the plates owning cells that were stalled in \
         each full {RECENT_MOTION_MYR:.0} Myr window of the history, the last window ending at \
         the present; stalled: {rule} let it move under {:.0} % of its step on average]",
        if timeline.is_empty() {
            "none".to_owned()
        } else {
            timeline.join(", ")
        },
        100.0 * STALLED_WALL_SCALE
    );
    match r.stalled_trench {
        Some([upper, lower, both, neither]) => println!(
            "stalled trench: upper plate only {:.0} %, lower plate only {:.0} %, both {:.0} %, \
             neither {:.0} % [present trench front cells by which plate of the pair is stalled]",
            100.0 * upper,
            100.0 * lower,
            100.0 * both,
            100.0 * neither
        ),
        None => println!("stalled trench: off [physical.rules = kinematic]"),
    }
    match r.slab_stalled {
        Some((above, all)) => println!(
            "slab mass deposited while stalled: {:.0} % of the mass above 660 km, {:.0} % of all \
             placed mass [share laid down while its downgoing plate had a wall share under {:.0} \
             % in the step]",
            100.0 * above,
            100.0 * all,
            100.0 * STALLED_WALL_SCALE
        ),
        None => println!("slab mass deposited while stalled: off [physical.rules = kinematic]"),
    }
    let o = &r.onsets;
    println!(
        "stall onsets: {} plates stalled over the history, {} of them with a welded partner; \
         for the rest the blocking contact is {:.0} cells at the median ({:.1} % of the plate's \
         continental cells, {:.0} % of the cells on its continent's edge), under 5 % of the \
         continental cells in {:.0} % of them [cells that stand on another continent after a \
         quarter step and do not now]",
        o.count,
        o.welded,
        o.median_cells,
        100.0 * o.median_of_continent,
        100.0 * o.median_of_edge,
        100.0 * o.small_share
    );
    print_breathe(&r.breathe);
    print_cut(&r.cut, r.breathe.cell_km);
    print_overlap(&r.breathe);
    print_contact(&r.breathe);
    print_far_seam(&r.breathe);
    let chains = r.chains.iter().filter(|c| c.is_chain()).count();
    println!(
        "chains: {chains} of {} plumes have a surviving hotspot chain ({CHAIN_MIN_VOLCANOES} or \
         more volcanoes over {CHAIN_MIN_KM:.0} km or more) [volcanoes the plume dropped that \
         survive to the present; consumed ones are gone]",
        r.chains.len()
    );
    for c in &r.chains {
        println!(
            "chain: plume {} born {:.0} Myr, {} volcanoes over {:.0} km, ages {:.0}-{:.0} Myr, {} \
             [distance wrapped, from the plume; share of pairs at least 1 km apart where the \
             nearer volcano is the younger]",
            c.plume,
            c.born_myr,
            c.volcanoes,
            c.length_km,
            c.age_myr.0,
            c.age_myr.1,
            c.ordered_share
                .map_or("no ordered pair".to_owned(), |v| format!(
                    "{:.0} % of pairs ordered",
                    100.0 * v
                ))
        );
    }
    match &r.swells {
        Some(swells) => {
            let highs = swells.lines.iter().filter(|l| l.peak_m > 0.0).count();
            let lows = swells.lines.len() - highs;
            println!(
                "swells: {highs} above +{SWELL_MIN_M:.0} m, {lows} below -{SWELL_MIN_M:.0} m \
                 [wrapped regions of the air-loaded dynamic topography on the {:.1} km solve grid]",
                swells.cell_km
            );
            for line in swells.lines.iter().take(MAX_SWELL_LINES) {
                println!(
                    "swell: {:+.0} m peak over {:.0} km2, half-height width {:.0} km, {:.0} % \
                     plume / {:.0} % slab, depth {:.0}-{:.0} km{} [one wrapped region; \
                     half-height width = equivalent diameter of the cells connected to the \
                     peak at or above half of it; source share by summed magnitude; depth = \
                     the layer contributing most at most of its cells; plate = the slowest \
                     plate under a plume in it]",
                    line.peak_m,
                    line.area_km2,
                    line.half_width_km,
                    100.0 * line.plume_share,
                    100.0 * (1.0 - line.plume_share),
                    line.top_km,
                    line.bottom_km,
                    line.plate_mm_yr
                        .map_or(String::new(), |v| format!(", plate {v:.0} mm/yr"))
                );
            }
        }
        None => println!("swells: off [physical.rules = kinematic]"),
    }
    let side_km = r.playable_blocks as f64 * WORLD_METRES_PER_BLOCK / 1000.0;
    let land_km2 = (r.land_share * side_km * side_km).max(f64::MIN_POSITIVE);
    let [at_low, at_mid, at_high] = r.level_upland_km2;
    let [low_m, mid_m, high_m] = LEVEL_UPLAND_HEIGHTS_M;
    println!(
        "level upland: {at_low:.0} km2 ({:.1} % of land) at or above {low_m:.0} m, {at_mid:.0} km2 \
         at or above {mid_m:.0} m, {at_high:.0} km2 at or above {high_m:.0} m; retro-arc \
         {:.0} km2 at or above {low_m:.0} m [land broad cells of the playable square whose broad \
         height range in the window of about {:.0} km around the cell (clipped at the square's \
         edge) is at most {LEVEL_UPLAND_RELIEF_M:.0} m; retro-arc by the history setting under \
         the cell]",
        100.0 * at_low / land_km2,
        r.level_upland_retro_arc_km2,
        2.0 * LEVEL_UPLAND_HALF_WINDOW_M / 1000.0
    );
    println!(
        "plateau: {:.0} km2 ({:.1} % of land) at strength {PLATEAU_STRENGTH_MIN} or more, median \
         height {} m where strength is {PLATEAU_TOP_STRENGTH} or more [land broad cells of the \
         playable square by the broad plateau layer]",
        r.plateau_km2,
        100.0 * r.plateau_km2 / land_km2,
        r.plateau_top_median_m
            .map_or("-".to_owned(), |m| format!("{m:.0}")),
    );
    let bands: Vec<String> = r
        .headroom_km2
        .iter()
        .zip(HEADROOM_EDGES_M)
        .enumerate()
        .map(|(k, (km2, from))| match HEADROOM_EDGES_M.get(k + 1) {
            Some(to) => format!("{from:.0}..{to:.0} m {km2:.0} km2"),
            None => format!("above {from:.0} m {km2:.0} km2"),
        })
        .collect();
    let [collision, retro_arc] = r.belt_heights;
    let belt = |name: &str, b: &BeltHeights| {
        format!(
            "{name} {:.0} km2 median {:.0} m, 99th percentile {:.0} m, max {:.0} m",
            b.area_km2, b.median_m, b.p99_m, b.max_m
        )
    };
    println!(
        "headroom: land by height {}; belt ground at or above {HEADROOM_BELT_MIN_M:.0} m: {}; {} \
         [land broad cells of the playable square; belt ground by the history setting under the \
         cell]",
        bands.join(", "),
        belt("collision", &collision),
        belt("retro-arc", &retro_arc)
    );
    let land_bands: Vec<String> = r
        .land_hypsometry
        .iter()
        .enumerate()
        .skip_while(|&(k, _)| k < HYPSOMETRY_EDGES_M.partition_point(|&e| e <= SEA_LEVEL_M))
        .map(|(k, share)| format!("{} {:.1} %", band_label(k), 100.0 * share))
        .collect();
    println!(
        "land hypsometry: {} [share of land cells (broad height above {SEA_LEVEL_M} m) by height \
         {over}]",
        land_bands.join(", ")
    );
    println!(
        "grid steps: land {:.2}, coast {:.2}; axis alignment: land {:.3}, coast {:.3} [land: \
         height steps across a {:.1} km history cell boundary over those inside a cell, minus 1, \
         on land-land edges of 4-adjacent broad cells; coast: share of land-water edges on those \
         boundaries over the share of all edges, minus 1; axis alignment: slope-weighted cos 4 \
         theta of the central-difference height gradient, 1 along the grid axes, 0 none, on land \
         and within {GRID_COAST_BAND_M} m of sea level; {over}]",
        r.grid.land_excess,
        r.grid.coast_excess,
        r.grid.land_axis,
        r.grid.coast_axis,
        COARSE_CELL_BLOCKS as f64 * WORLD_METRES_PER_BLOCK / 1000.0
    );
    let s = &r.seams;
    println!(
        "seams: {} shared edges, {} over the bar; excess max {:.1} m, mean {:.2} m [per shared \
         edge of two built regions at 400 m: the 99th percentile of the steps across it less the \
         larger 99th percentile of the steps on the lines beside it, 0 when below; bar: across \
         over {SEAM_FACTOR} x beside + {SEAM_SLACK_M} m]",
        s.edges, s.seams, s.max_excess_m, s.mean_excess_m
    );
    let w = &r.swap;
    let verdict = if w.within_tolerance() {
        "within"
    } else {
        "outside"
    };
    println!(
        "swap: {} windows: height difference mean {:.1} m, max {:.1} m, {verdict} the tolerance \
         ({SWAP_MEAN_M} m mean, {SWAP_MAX_M} m max); hillshade difference mean {:.4}, max {:.4} \
         [built regions at 400 m against the broad pass at {cell_m:.0} m over the same area, \
         means over windows of {:.0} km; hillshade as the viewer draws it, 0..1]",
        w.windows,
        w.height_mean_m,
        w.height_max_m,
        w.shade_mean,
        w.shade_max,
        SWAP_WINDOW_M / 1000.0
    );
    println!(
        "disk: world sidecars and broad tiles {:.0} MiB; {} region files {:.0} MiB",
        r.broad_bytes as f64 / MIB,
        r.regions_built,
        r.region_bytes as f64 / MIB
    );
}

/// p50 and max of `values` (nearest rank); zeros when empty.
fn median_max(values: &[f64]) -> (f64, f64) {
    if values.is_empty() {
        return (0.0, 0.0);
    }
    let mut v = values.to_vec();
    v.sort_by(f64::total_cmp);
    (v[(v.len() - 1) / 2], v[v.len() - 1])
}

/// p10, p50 and p90 of `values` (nearest rank); zeros when empty.
fn deciles(values: &[f64]) -> [f64; 3] {
    if values.is_empty() {
        return [0.0; 3];
    }
    let mut v = values.to_vec();
    v.sort_by(f64::total_cmp);
    [0.1, 0.5, 0.9].map(|q| v[((v.len() - 1) as f64 * q).round() as usize])
}

/// Share of `a` in `b` as a percentage, 0 when `b` is 0.
fn pct(a: usize, b: usize) -> f64 {
    if b == 0 {
        0.0
    } else {
        100.0 * a as f64 / b as f64
    }
}

/// Plan 02.8-02's measure lines after the census: the block sample regions
/// and their build times, block-scale roughness by setting, pass crossings
/// and fronts of long belts, and dome candidates; with --blocks-out, the
/// hillshades and the window table.
fn print_measures(
    world: &world::World,
    grid: &passes::PlayableGrid,
    samples: Vec<blocks::SampleRegion>,
    times: &RegionTimes,
    grid_s: f64,
    args: &ReportArgs,
) -> Result<(), String> {
    for (index, (_, t)) in times {
        if let Some(t) = t {
            println!(
                "region ({}, {}) built in {t:.1} s [wall time from its start to its file, with \
                 the other regions building beside it]",
                index.0, index.1
            );
        }
    }
    let names: Vec<String> = samples
        .iter()
        .map(|s| {
            format!(
                "({}, {}) {} land {:.0} %",
                s.index.0,
                s.index.1,
                s.for_setting.map_or("by hash", |k| uplift::SETTINGS[k]),
                100.0 * s.land_share
            )
        })
        .collect();
    println!(
        "block sample regions: {} [per setting, the region with the most broad land of it, then \
         regions by a hash of the seed, up to {}, each with at least {:.0} % of its core on \
         land; built only with --blocks-out; playable grid and choice in {grid_s:.1} s]",
        names.join("; "),
        blocks::SAMPLE_REGIONS,
        100.0 * blocks::SAMPLE_REGION_LAND_MIN
    );
    let started = Instant::now();
    let scale = blocks::block_scale(world, samples).map_err(|e| e.to_string())?;
    let blocks_s = started.elapsed().as_secs_f64();
    print_blocks(&scale, blocks_s);
    let started = Instant::now();
    let belts = passes::belt_lines(grid);
    let passes_s = started.elapsed().as_secs_f64();
    print_passes(&belts, grid.cell_km, passes_s);
    let started = Instant::now();
    let domes = interiors::dome_candidates(grid);
    print_domes(&domes, started.elapsed().as_secs_f64());
    if let Some(dir) = &args.blocks_out {
        crate::blocks_out::write(world, &scale, dir)?;
    }
    Ok(())
}

fn print_blocks(scale: &blocks::BlockScale, seconds: f64) {
    if scale.built.is_empty() {
        println!(
            "blocks: not measured: no block sample region is built (ask for them with \
             --blocks-out)"
        );
        return;
    }
    let built: Vec<String> = scale
        .built
        .iter()
        .map(|i| format!("({}, {})", i.0, i.1))
        .collect();
    println!(
        "blocks: {} windows of {} blocks kept of {} tries in {} sample regions ({}) in \
         {seconds:.1} s [windows placed by a hash of the seed and try inside the built sample \
         regions, aligned to the 16-block cells, kept with at least {:.0} % land; columns from \
         world_column at 5 m a block (what the game builds), land = dry columns; setting = \
         setting_of on the detail cell's orogeny type and age; gentle: lattice points {} blocks \
         apart rising at most 1 and at most 2 blocks; relief: highest minus lowest land surface \
         in each {}-block tile (tiles at least half land), the whole window, each 16-block cell \
         all on land, and the {}-block square around the window (the relief cap's block-scale \
         case, bar {} blocks up); steps: adjacent columns; high: land at least {} blocks above \
         the sea surface (3 km); window-level numbers are filed under the window's main \
         setting]",
        scale.windows.len(),
        blocks::WINDOW_BLOCKS,
        scale.tries,
        scale.built.len(),
        built.join(", "),
        100.0 * blocks::WINDOW_LAND_MIN,
        blocks::SLOPE_BLOCKS,
        blocks::RELIEF_BLOCKS,
        blocks::CAP_BLOCKS,
        blocks::CAP_RISE_BLOCKS,
        blocks::HIGH_BLOCKS,
    );
    let ints = |v: &[i32]| v.iter().map(|&x| f64::from(x)).collect::<Vec<f64>>();
    for (k, s) in scale.settings.iter().enumerate() {
        let name = uplift::SETTINGS.get(k).copied().unwrap_or("all land");
        if s.columns == 0 {
            println!("blocks, {name}: no land columns");
            continue;
        }
        let pairs: usize = s.steps.iter().sum();
        let tile = deciles(&ints(&s.relief_tiles));
        let window = deciles(&ints(&s.window_relief));
        let cell = deciles(&ints(&s.cell_relief));
        let cap = ints(&s.cap_relief);
        let (cap_p50, cap_max) = median_max(&cap);
        let over = s
            .cap_relief
            .iter()
            .filter(|&&r| r > blocks::CAP_RISE_BLOCKS)
            .count();
        println!(
            "blocks, {name}: {} land columns, {} windows; gentle at most 1 per 16 {:.1} %, at \
             most 2 per 16 {:.1} % ({} samples); relief p50 within 64 blocks {:.0}, within the \
             window {:.0}; steps 0/1/2/3+ {:.1}/{:.1}/{:.1}/{:.1} %; relief within a 16-block \
             cell p50/p90 {:.0}/{:.0}; steepest step {}; relief over 400 blocks p50 {:.0}, max \
             {:.0}, over {} in {} windows; high {:.2} %",
            s.columns,
            s.window_relief.len(),
            pct(s.gentle[0], s.slope_samples),
            pct(s.gentle[1], s.slope_samples),
            s.slope_samples,
            tile[1],
            window[1],
            pct(s.steps[0], pairs),
            pct(s.steps[1], pairs),
            pct(s.steps[2], pairs),
            pct(s.steps[3], pairs),
            cell[1],
            cell[2],
            s.steepest,
            cap_p50,
            cap_max,
            blocks::CAP_RISE_BLOCKS,
            over,
            pct(s.high, s.columns),
        );
    }
}

fn print_passes(belts: &[passes::BeltLine], cell_km: f64, seconds: f64) {
    println!(
        "long belts: {} young, {} relict in {seconds:.1} s [4-connected land of belt codes \
         (collision, arc, terrane, retro-arc) at the {:.0} m broad cell, young and relict \
         (ended over 10 Myr ago) apart, principal-axis length at least {RANGE_MIN_LENGTH_KM:.0} \
         km and length over mean width at least {RANGE_MIN_ELONGATION}; transects every {:.0} \
         km along the axis, corridor {:.0} km along strike reaching {:.0} km past the belt \
         (proposals S, W, M); pass: the lowest height joining land beyond the belt on both \
         sides through the corridor's land; crest: the highest belt cell on the transect line; \
         grade: the gentlest route's steepest grade between neighbouring cells at or under the \
         pass height; a transect is skipped where the belt spans over {:.0} km across it; \
         front: foreland = median height of land of no belt code {:.0}-{:.0} km outside, rise \
         = inward distance where the median height in {:.0} km bins first passes foreland + \
         500, + 1,000, + 2,000 m (on belt cells nearer that land than the sea), body = median \
         height at least {:.0} km inside]",
        belts.iter().filter(|b| b.young).count(),
        belts.iter().filter(|b| !b.young).count(),
        cell_km * 1000.0,
        passes::TRANSECT_SPACING_KM,
        passes::CORRIDOR_WIDTH_KM,
        passes::CORRIDOR_REACH_KM,
        passes::CORRIDOR_MAX_ACROSS_KM,
        passes::FORELAND_KM.0,
        passes::FORELAND_KM.1,
        passes::FRONT_BIN_KM,
        passes::BODY_INSIDE_KM,
    );
    let km = |v: Option<f64>| v.map_or_else(|| "-".to_owned(), |d| format!("{d:.0}"));
    for (k, b) in belts.iter().enumerate() {
        let crossed: Vec<&passes::Transect> =
            b.transects.iter().filter(|t| t.pass_m.is_some()).collect();
        let ratios: Vec<f64> = crossed
            .iter()
            .map(|t| f64::from(t.pass_m.unwrap_or(0.0)) / f64::from(t.crest_m))
            .collect();
        let low = ratios
            .iter()
            .filter(|&&r| r <= passes::PASS_FRACTION)
            .count();
        let grades: Vec<f64> = crossed.iter().filter_map(|t| t.grade_pct).collect();
        let r = deciles(&ratios);
        let g = deciles(&grades);
        let front = b.front.map_or_else(
            || "front: none (no land of no belt code beside it)".to_owned(),
            |f| {
                format!(
                    "front: foreland {:.0} m, +500 m at {} km, +1,000 m at {} km, +2,000 m at \
                     {} km, body {} m",
                    f.foreland_m,
                    km(f.rise_km[0]),
                    km(f.rise_km[1]),
                    km(f.rise_km[2]),
                    km(f.body_m)
                )
            },
        );
        println!(
            "long belt {} ({}, {:.0} km, {:.0} km2): {} transects, {} skipped, {} with no land \
             crossing, {} with pass at most {} x crest; pass/crest p10/p50/p90 \
             {:.2}/{:.2}/{:.2}; grade p50/p90 {:.1}/{:.1} %; {front}",
            k + 1,
            if b.young { "young" } else { "relict" },
            b.length_km,
            b.area_km2,
            b.transects.len(),
            b.skipped,
            b.transects.len() - crossed.len(),
            low,
            passes::PASS_FRACTION,
            r[0],
            r[1],
            r[2],
            g[1],
            g[2],
        );
    }
    for young in [true, false] {
        let set: Vec<&passes::BeltLine> = belts.iter().filter(|b| b.young == young).collect();
        let all: Vec<&passes::Transect> = set.iter().flat_map(|b| &b.transects).collect();
        let crossed: Vec<&&passes::Transect> = all.iter().filter(|t| t.pass_m.is_some()).collect();
        let ratios: Vec<f64> = crossed
            .iter()
            .map(|t| f64::from(t.pass_m.unwrap_or(0.0)) / f64::from(t.crest_m))
            .collect();
        let low = ratios
            .iter()
            .filter(|&&r| r <= passes::PASS_FRACTION)
            .count();
        let grades: Vec<f64> = crossed.iter().filter_map(|t| t.grade_pct).collect();
        let fronts: Vec<passes::Front> = set.iter().filter_map(|b| b.front).collect();
        let rise = |k: usize| -> Vec<f64> { fronts.iter().filter_map(|f| f.rise_km[k]).collect() };
        let bodies: Vec<f64> = fronts.iter().filter_map(|f| f.body_m).collect();
        let forelands: Vec<f64> = fronts.iter().map(|f| f.foreland_m).collect();
        let r = deciles(&ratios);
        let g = deciles(&grades);
        let (r500, r1000, r2000) = (deciles(&rise(0)), deciles(&rise(1)), deciles(&rise(2)));
        let body = deciles(&bodies);
        let foreland = deciles(&forelands);
        println!(
            "passes, {} belts: {} belts, {} transects, {} with no land crossing ({:.1} %), {} \
             with pass at most {} x crest ({:.1} % of crossings); pass/crest p10/p50/p90 \
             {:.2}/{:.2}/{:.2}; grade p50/p90 {:.1}/{:.1} %",
            if young { "young" } else { "relict" },
            set.len(),
            all.len(),
            all.len() - crossed.len(),
            pct(all.len() - crossed.len(), all.len()),
            low,
            passes::PASS_FRACTION,
            pct(low, crossed.len()),
            r[0],
            r[1],
            r[2],
            g[1],
            g[2],
        );
        println!(
            "fronts, {} belts: {} with a front; foreland p50 {:.0} m; +500 m at p50/p90 \
             {:.0}/{:.0} km ({} reached), +1,000 m at {:.0}/{:.0} km ({}), +2,000 m at \
             {:.0}/{:.0} km ({}); body p50/p90 {:.0}/{:.0} m ({})",
            if young { "young" } else { "relict" },
            fronts.len(),
            foreland[1],
            r500[1],
            r500[2],
            rise(0).len(),
            r1000[1],
            r1000[2],
            rise(1).len(),
            r2000[1],
            r2000[2],
            rise(2).len(),
            body[1],
            body[2],
            bodies.len(),
        );
    }
}

fn print_domes(domes: &[interiors::DomeCandidate], seconds: f64) {
    let found: Vec<&interiors::DomeCandidate> = domes.iter().filter(|d| d.is_dome()).collect();
    println!(
        "domes: {} of {} candidates in {seconds:.1} s [interior land (craton or platform, or \
         relict belt) averaged on {:.0} km cells; candidate: connected interior cells whose \
         {:.0} km mean stands above their {:.0} km mean (both over interior land only), at \
         least {:.0} m above it somewhere (a proposal); dome: {:.0}-{:.0} km across (bounding \
         box) with median {:.0} km relief at most {:.0} m]",
        found.len(),
        domes.len(),
        interiors::DOME_CELL_KM,
        interiors::DOME_INNER_KM,
        interiors::DOME_OUTER_KM,
        interiors::DOME_RISE_M,
        interiors::DOME_ACROSS_KM.0,
        interiors::DOME_ACROSS_KM.1,
        interiors::DOME_RELIEF_WINDOW_KM,
        interiors::DOME_RELIEF_M,
    );
    let listed_km = interiors::DOME_ACROSS_KM.0 / 2.0;
    let small = domes.iter().filter(|d| d.across_km < listed_km).count();
    println!(
        "dome candidates under {listed_km:.0} km across: {small} (not listed one by one) [as \
         for domes]"
    );
    for (k, d) in domes.iter().enumerate() {
        if d.across_km < listed_km {
            continue;
        }
        println!(
            "dome candidate {}: {:.0} km across, {:.0} km2, rise {:.0} m, relief p50 {:.0} m, \
             relict belt {:.0} % of it, {}",
            k + 1,
            d.across_km,
            d.area_km2,
            d.rise_m,
            d.relief_m,
            100.0 * d.relict_share,
            if d.is_dome() { "dome" } else { "not a dome" }
        );
    }
}

/// Plan 02.8-02's island lines: landmasses by size band, every landmass of
/// 1,000 km2 or more, the mid-size islands, and the arc chains.
fn print_landmasses(r: &WorldReport, over: &str) {
    let m = &r.landmasses;
    let edge = |k: usize| format!("{:.0}", islands::SIZE_BANDS_KM2[k]);
    let bands: Vec<String> = m
        .bands
        .iter()
        .enumerate()
        .map(|(k, count)| match k {
            0 => format!("under {} km2 {count}", edge(0)),
            5 => format!("{} km2 or more {count}", edge(4)),
            k => format!("{}-{} km2 {count}", edge(k - 1), edge(k)),
        })
        .collect();
    println!(
        "landmasses by size: {} [the census's landmasses: broad height above 0 m {over}, \
         4-connected; the continent line's {CONTINENT_KM2:.0} km2 rule is unchanged]",
        bands.join(", ")
    );
    println!(
        "landmasses of {:.0} km2 or more: {} [largest first; across as for continents; \
         continental: share of its cells on continental crust; rifted: most of its continental \
         cells on a plate a microcontinent rift tore off (the sliver rule); gap: the shortest \
         distance between the centres of its cells and those of any larger landmass less one \
         cell, searched to {:.0} km]",
        islands::LISTED_MIN_KM2,
        m.listed.len(),
        islands::GAP_SEARCH_KM
    );
    for (k, l) in m.listed.iter().enumerate() {
        let gap = match l.gap {
            islands::Gap::Largest => "none (largest)".to_owned(),
            islands::Gap::Km(g) => format!("{g:.0} km"),
            islands::Gap::Beyond => format!("over {:.0} km", islands::GAP_SEARCH_KM),
        };
        println!(
            "landmass {}: {:.0} km2, {:.0} km across, continental {:.0} %, rifted {}, gap to a \
             larger landmass {gap}",
            k + 1,
            l.area_km2,
            l.across_km,
            100.0 * l.continental_share,
            if l.rifted { "yes" } else { "no" },
        );
    }
    println!(
        "mid-size islands ({:.0}-{:.0} km across, V28.009): {} offshore of {} in the size range \
         [landmasses of at least {:.0} km2 other than the largest whose extent is {:.0}-{:.0} km; \
         offshore: a sea gap of at least {:.0} km (a proposal) to every larger landmass]",
        islands::MID_SIZE_ACROSS_KM.0,
        islands::MID_SIZE_ACROSS_KM.1,
        m.mid_size_offshore,
        m.mid_size_in_range,
        islands::LISTED_MIN_KM2,
        islands::MID_SIZE_ACROSS_KM.0,
        islands::MID_SIZE_ACROSS_KM.1,
        islands::OFFSHORE_GAP_KM
    );
    let chains = &r.arc_chains;
    let shares: Vec<f64> = chains.iter().map(|c| c.above_share).collect();
    let runs: Vec<f64> = chains.iter().map(|c| c.longest_above_km).collect();
    let lengths: Vec<f64> = chains.iter().map(|c| c.length_km).collect();
    let (share_p50, _) = median_max(&shares);
    let (run_p50, run_max) = median_max(&runs);
    let (length_p50, length_max) = median_max(&lengths);
    println!(
        "arc chains: {} of at least {CHAIN_MIN_VOLCANOES} cones ({} cones); length p50 {:.0} km, \
         max {:.0} km; share above sea p50 {:.1} %; longest run above sea p50 {:.0} km, max \
         {:.0} km; arc islands {} [arc volcanoes in the playable square, linked when on one \
         plate, at most {:.0} km apart (the arc spacing cap, 3 x 65 km) and at most {:.0} Myr \
         apart in age (a proposal); a chain is a linked group, its spine the longest path of \
         its minimum spanning tree; above sea: broad height above 0 m along the straight \
         segments between the spine's cones, once per broad cell; arc islands as in the \
         islands line]",
        chains.len(),
        chains.iter().map(|c| c.cones).sum::<usize>(),
        length_p50,
        length_max,
        100.0 * share_p50,
        run_p50,
        run_max,
        r.census.islands.arc,
        islands::ARC_LINK_KM,
        islands::ARC_AGE_WINDOW_MYR
    );
}

/// `x` as a whole number of km, or `-` when absent.
/// Plan 02.6-08's cut lines: the world's cut rule, every rule's choice on
/// this history, and the square's land after the world's cut.
fn print_cut(c: &tethys_engine::report::world::CutReport, cell_km: f64) {
    use tethys_engine::world::cut_rule::{COAST_EDGE_CELLS, CoastRank, CutRule};
    let filter = format!(
        "land above sea level of the history on the {cell_km:.1} km coarse cells (coarse \
         structural elevation above 0 m); continent: a 4-connected piece of it of at least \
         {CONTINENT_KM2:.0} km2; sliced: a continent with a cell in the window not wholly inside \
         the border band's inner square and not kept or drowned whole; drowned: drowned whole by \
         the coast rule; kept in the band: kept whole by the coast rule while reaching into the \
         band; land: land above sea in the square after the border (band land counts unless the \
         rule drops it: under legacy, no_slice and spread the inner square, under coast the kept \
         pieces, at least {COAST_EDGE_CELLS} cells from the edge); middle = central square of half \
         the area"
    );
    for ch in &c.choices {
        let own = if ch.rule == c.rule
            && (ch.rule != CutRule::Coast || ch.coast_rank == Some(c.coast_rank))
        {
            ", the world's cut"
        } else {
            ""
        };
        // Plan 02.6-08's coast ranking reads (e8), plan 02.6-10's (e10),
        // the default's (e).
        let letter = ch
            .coast_rank
            .map_or_else(|| ch.rule.letter(), CoastRank::letter);
        let rank = ch
            .coast_rank
            .map_or_else(String::new, |r| format!(", {}", r.words()));
        println!(
            "cut rule ({letter}) {:?}{rank}{own}: window at domain cell ({}, {}), {} cells a side, \
             centre {:.0} km from today's; {} continents sliced ({:.0} km2), {} drowned whole \
             ({:.0} km2), {} kept whole in the band; land {:.1} % of the square; middle {:.1} %, \
             rim {:.1} %, middle/rim {:.2}{}; {} [{filter}]",
            ch.rule,
            ch.offset.0,
            ch.offset.1,
            ch.side,
            ch.from_today_km,
            ch.sliced,
            ch.sliced_km2,
            ch.drowned,
            ch.drowned_km2,
            ch.kept_in_band,
            100.0 * ch.land_share,
            100.0 * ch.middle,
            100.0 * ch.rim,
            ch.ratio(),
            ch.open_coast.map_or_else(String::new, |o| format!(
                "; coast facing open sea {:.0} %",
                100.0 * o
            )),
            ch.note
        );
    }
    let a = &c.after;
    let l = &a.landscape;
    println!(
        "after the cut ({:?}): land {:.1} % of the square; {} continents, largest {:.0} % of the \
         land ({}); sea gap median {} km, worst {} km; coast facing open sea {}; land spread \
         middle {:.1} %, rim {:.1} %, ratio {:.2} [land above sea level of the history on the \
         {cell_km:.1} km coarse cells of the playable square with the world's border taper applied \
         at each cell centre as the broad pass applies it (pulled toward the abyss); the \
         room-to-breathe measures of the playable square on that land; rule {}]",
        c.rule,
        100.0 * a.land_share,
        l.continents,
        100.0 * l.largest_share,
        if l.is_breakup() {
            "broken up"
        } else {
            "not broken up"
        },
        km(l.gap.median_km),
        km(l.gap.worst_km),
        l.coast.map_or_else(
            || "-".to_owned(),
            |o| format!("{:.0} %", 100.0 * o.open_share)
        ),
        100.0 * a.spread.middle,
        100.0 * a.spread.rim,
        a.spread.ratio(),
        match c.rule {
            CutRule::Legacy => "legacy (today's cut)",
            CutRule::NoSlice => "no_slice",
            CutRule::Coast => "coast",
            CutRule::Spread => "spread",
        }
    );
    print_fusing("fusing (playable square)", &a.fusing, cell_km, "");
    for (rank, after) in &c.coast_after {
        let l = &after.landscape;
        print_fusing(
            &format!("fusing (cut rule ({}))", rank.letter()),
            &after.fusing,
            cell_km,
            &format!(
                "; the square of the coast rule ranked {} on this history, not the world's cut \
                 unless it is cut rule (e) under cut.rule = coast: land {:.1} % of the square, \
                 {} continents",
                rank.words(),
                100.0 * after.land_share,
                l.continents
            ),
        );
    }
    for (below, (necks, cells), after) in &c.necks_after {
        print_fusing(
            &format!("fusing (cut rule (e), necks under {below:.0} m drowned)"),
            &after.fusing,
            cell_km,
            &format!(
                "; option (e) on this history: the world's coast cut with the land bridges under \
                 the neck width whose median height is at most {below:.0} m drowned to a strait \
                 (cut.drown_necks_m): {necks} necks, {cells} land cells ({:.0} km2) taken; land \
                 {:.1} % of the square against {:.1} %",
                *cells as f64 * cell_km * cell_km,
                100.0 * after.land_share,
                100.0 * a.land_share
            ),
        );
    }
}

/// The fusing line (plans 02.6-10 and 02.6-11) for `f`, labelled `label`,
/// with `extra` appended to its filter: a reported number with an outlier
/// flag, not a bar (DEC-P25-16).
pub(crate) fn print_fusing(
    label: &str,
    f: &tethys_engine::report::breathe::Fusing,
    cell_km: f64,
    extra: &str,
) {
    use tethys_engine::report::breathe::{
        NECK_KM, OUTLIER_GAP_KM, OUTLIER_LARGEST_SHARE, OUTLIER_NECK_POINTS, SEPARATING_KM,
    };
    println!(
        "{label}: largest landmass {:.0} % of the land with water under {SEPARATING_KM:.0} km \
         filled ({} continents; {:.0} % as it stands; the filled water adds {:.1} % to the land); \
         after cutting necks under {NECK_KM:.0} km {:.0} % ({:.0} % of the land left); necks \
         hold {:.0} points; sea gap median {} km; {} [land above sea level of the history on the \
         {cell_km:.1} km coarse cells of the playable square after the world's border taper, as \
         on the after-the-cut line; water narrower than {SEPARATING_KM:.0} km does not separate: \
         it is filled first by a morphological closing with a disc of radius {:.0} km plus half \
         a cell (the sea opened as the necks are), and every measure but \"as it stands\" reads \
         the filled land; largest: the largest continent's share of that land; necks cut by a \
         morphological opening with the same disc (erosion keeps a land cell whose centre lies \
         further than that from every sea cell's centre, dilation by the same disc), then the \
         largest 4-connected piece of what is left as a share of what is left; necks hold: the \
         difference in points; sea gap: each continent's smallest, median, as on the sea-gap \
         lines; outlier: largest at least {:.0} % and (necks hold more than \
         {OUTLIER_NECK_POINTS:.0} points or sea gap median under {OUTLIER_GAP_KM:.0} km, none \
         with one continent); a reported number and flag, not a bar or gate (DEC-P25-16), \
         calibrated in plan 02.6-11 on the user's 54 verdicts so far (52 match){extra}]",
        100.0 * f.largest_share,
        f.continents,
        100.0 * f.raw_largest_share,
        100.0 * f.filled_land,
        100.0 * f.opened_share,
        100.0 * f.opened_land,
        f.neck_points(),
        km(f.gap_median_km),
        if f.is_outlier() {
            "outlier: likely reads as one mass"
        } else {
            "in the approved range"
        },
        0.5 * SEPARATING_KM,
        100.0 * OUTLIER_LARGEST_SHARE,
    );
}

fn km(x: Option<f64>) -> String {
    x.map_or_else(|| "-".to_owned(), |v| format!("{v:.0}"))
}

/// The room-to-breathe lines (phase 02.6).
/// How the stall lines name the rule that holds plates back.
fn contact_rule(contact: Contact) -> &'static str {
    match contact {
        Contact::Legacy => "the wall rule (history.contact = legacy)",
        Contact::Proportional => {
            "the contact rule (history.contact = proportional: the contact factor in place of \
             the wall scale, same threshold)"
        }
    }
}

/// The overlap budget: continental crust consumed under another continent
/// and the thickening it became.
fn print_overlap(b: &BreatheReport) {
    let h = &b.history;
    println!(
        "history settings: contact {:?}, overlap {:?}, dispersal.landmass {}, \
         dispersal.landmasses {}, dispersal.budget {}, dispersal.swirl_deg {}, \
         dispersal.sideways {}, stiff_residual {}, stiff_radius_km {}, contact_measure {:?}, \
         contact_scale_km {}, contact_drive_km2 {}, terrane_weld_km2 {}, collision_weld_myr \
         {}, late {:?} (in force {:?}), late_myr {}{} [the world-only history section; legacy: \
         Legacy, Keep, 0.55, 1, 0, 0, 0; stiff_residual and stiff_radius_km are read only under \
         overlap = stiff; contact_measure, terrane_weld_km2, collision_weld_myr and late under \
         contact = proportional (welds 0 = off; the legacy contact rule runs the attractors, \
         DEC-P25-13); contact_scale_km and contact_drive_km2 under contact_measure = length; \
         late_myr unless the late rule in force is attractors or none]",
        h.contact,
        h.overlap,
        h.landmass,
        h.landmasses,
        h.budget,
        h.swirl_deg,
        h.sideways,
        h.stiff_residual,
        h.stiff_radius_km,
        h.contact_measure,
        h.contact_scale_km,
        h.contact_drive_km2,
        h.terrane_weld_km2,
        h.collision_weld_myr,
        h.late,
        h.late_in_force(),
        h.late_myr,
        if h.is_legacy() { " (legacy)" } else { "" }
    );
    let o = &b.overlap;
    let cell_km2 = b.cell_km * b.cell_km;
    let km3 = |m_cells: f64| m_cells / 1000.0 * cell_km2;
    let fate = match b.history.contact {
        Contact::Legacy => "history.contact = legacy: deleted",
        Contact::Proportional => "history.contact = proportional: thickened, next line",
    };
    println!(
        "crust lost to overlap: {:.0} km2 of continental crust, {:.0} km3 [continental cells of \
         the plates the gathers consumed under another plate's continental crust over the \
         history, on the {:.1} km coarse cells; volume = thickness x cell area; {fate}]",
        o.lost_cells as f64 * cell_km2,
        km3(o.lost_m_cells),
        b.cell_km
    );
    match b.history.contact {
        Contact::Legacy => println!(
            "overlap thickening: off [history.contact = legacy deletes the overlapped crust]"
        ),
        Contact::Proportional => println!(
            "overlap thickening: {:.0} km3 moved into thicker crust, {:.0} km3 returned to the \
             mantle, {:.0} km3 unplaced, balance {:.3} % of the volume lost, {} [continental \
             crust of any plate within {:.0} km of each consumed cell, weighted by smoothstep(1 \
             - d / R), capped at {:.0} km thick; {}; balance = (thickened + returned) / lost, \
             tolerance {:.1} %; the contact factor stiffens as the crust within {:.0} km of a \
             contact fills toward the cap]",
            km3(o.thickened_m_cells),
            km3(o.returned_m_cells),
            km3(o.unplaced_m_cells),
            100.0 * o.balance(),
            if (1.0 - o.balance()).abs() <= OVERLAP_BALANCE_TOLERANCE {
                "holds"
            } else {
                "does not hold"
            },
            THICKEN_RADIUS_KM,
            THICKEN_CAP_M / 1000.0,
            match b.history.overlap {
                OverlapRule::Keep => format!(
                    "history.overlap = keep: the radius doubled up to {THICKEN_WIDENINGS} times \
                     for what finds no room"
                ),
                OverlapRule::Cap => "history.overlap = cap: what finds no room within the \
                                     radius goes back to the mantle"
                    .to_owned(),
                OverlapRule::Stiff => format!(
                    "history.overlap = stiff: thickened within {:.0} km, what finds no room \
                     goes back to the mantle and still fills the belt in the room term as keep \
                     would spread it, contact residual {}",
                    b.history.stiff_radius_km, b.history.stiff_residual
                ),
            },
            100.0 * OVERLAP_BALANCE_TOLERANCE,
            ROOM_RADIUS_KM
        ),
    }
    if b.history.contact == Contact::Proportional {
        println!(
            "overlap returned to the mantle: {:.0} km3, {:.1} % of the overlap [history.overlap = \
             {}; consumed crust with no room under the {:.0} km cap within {:.0} km of the \
             contact; always 0 under keep]",
            km3(o.returned_m_cells),
            100.0 * o.returned_share(),
            match b.history.overlap {
                OverlapRule::Keep => "keep",
                OverlapRule::Cap => "cap",
                OverlapRule::Stiff => "stiff",
            },
            THICKEN_CAP_M / 1000.0,
            THICKEN_RADIUS_KM
        );
    }
    if b.history.overlap == OverlapRule::Stiff && b.history.contact == Contact::Proportional {
        println!(
            "stiff fill: {:.0} km3 of the returned volume, {:.1} % of it [history.overlap = \
             stiff: the returned volume spread as keep would spread it beyond the stiff radius, up to the {:.0} km cap with the thickness; it counts in the contact factor's room \
             term within {:.0} km and relaxes like thickness; it adds no thickness or height]",
            km3(o.fill_m_cells),
            100.0 * o.fill_m_cells / o.returned_m_cells.max(f64::MIN_POSITIVE),
            THICKEN_CAP_M / 1000.0,
            ROOM_RADIUS_KM
        );
    }
    let p = &b.plateau;
    println!(
        "plateau: land {:.1} % of the domain, of it above 1000 m {:.1} %, above 2000 m {:.1} %, \
         above 3000 m {:.1} %; continental crust thickness p50 {:.1} km, p90 {:.1} km, max {:.1} \
         km [land = coarse structural elevation above 0 m on the whole wrapped domain at the \
         {:.1} km history cell (no relief, swell or shelf); thickness of the present \
         continental cells]",
        100.0 * p.land_share,
        100.0 * p.above[0],
        100.0 * p.above[1],
        100.0 * p.above[2],
        p.thickness_km.0,
        p.thickness_km.1,
        p.thickness_km.2,
        b.cell_km
    );
    let collision_rule = match b.history.contact {
        Contact::Legacy => "the collision rule thickens each belt at the nominal closing rate",
        Contact::Proportional => {
            "the overlap thickening replaces the collision rule's nominal-rate thickening, which \
             only stamps the belt"
        }
    };
    println!(
        "thickening by source: overlap {:.0} km3, collision rule {:.0} km3 [continental crust \
         thickness added over the history, after the {:.0} km cap; overlap = consumed crust put \
         back near the contact; collision rule = nominal closing rate x step and the restore of \
         rifted crust in the belt; {collision_rule}]",
        km3(o.thickened_m_cells),
        km3(o.collision_m_cells),
        THICKEN_CAP_M / 1000.0
    );
}

/// One travel-after-contact line.
fn print_after_contact(label: &str, start: &str, a: &AfterContactStats) {
    let windows: Vec<String> = a
        .factor_windows
        .iter()
        .map(|(f, k)| format!("{f:.2} ({k})"))
        .collect();
    println!(
        "travel after {label}: {} continental plates; travel to stall p50 {:.0} km, p90 {:.0} km, \
         max {:.0} km, time p50 {:.1} Myr, stalled {:.0} %; first contact p50 at {:.0} Myr; \
         contact share p50 {:.3}, room p50 {:.2}; travel p50 small / large plates {:.0} / {:.0} \
         km, low / high contact share {:.0} / {:.0} km; contact factor by {:.0} Myr window after \
         first contact (median, plates): {} [plates of at least the wall rule's continent size \
         whose weld group's contact share first rose {start}; travel = realised displacement from \
         the start of that step until the plate's realised speed over {:.0} Myr first falls under \
         {:.0} mm/yr (stalled) or the present; small / large = below / above the median \
         continental area at first contact; low / high = below / above the median mean contact \
         share while in contact; factor = the step's share of its nominal move; diagnostic only]",
        a.plates,
        a.travel_km.0,
        a.travel_km.1,
        a.travel_km.2,
        a.time_myr,
        100.0 * a.stalled_share,
        a.first_t_myr,
        a.share,
        a.room,
        a.by_size_km.0,
        a.by_size_km.1,
        a.by_share_km.0,
        a.by_share_km.1,
        AFTER_CONTACT_WINDOW_MYR,
        windows.join(" "),
        RECENT_MOTION_MYR,
        STALLED_MIN_NOMINAL_MM_YR
    );
}

/// Plan 02.6-05's travel after firm contact by share or length, with the
/// tail and the contact measure in force.
fn print_tail(b: &BreatheReport, a: &AfterContactStats) {
    let h = &b.history;
    let measure = match h.contact_measure {
        ContactMeasure::Share => {
            "contact_measure = share: the factor reads the contact share".to_owned()
        }
        ContactMeasure::Length => format!(
            "contact_measure = length: the factor reads min(contact length / {} km, 1) x \
             min(1, {} km2 / weld-group area)",
            h.contact_scale_km, h.contact_drive_km2
        ),
    };
    let longest: Vec<String> = a
        .longest
        .iter()
        .map(|&(t, area, cont, len)| {
            format!(
                "{t:.0} km (group {:.2} M km2, continent {:.2} M km2, contact {len:.0} km)",
                area / 1e6,
                cont / 1e6
            )
        })
        .collect();
    println!(
        "travel after firm contact by share or length: {} continental plates; travel to stall \
         p50 {:.0} km, p90 {:.0} km, max {:.0} km, past {TAIL_KM:.0} km {}; time p50 {:.1} Myr, \
         stalled {:.0} %; first p50 at {:.0} Myr; weld-group area p50 {:.2} M km2, contact length \
         p50 {:.0} km; travel p50 small / large plates {:.0} / {:.0} km; longest {TAIL_LIST}: {} \
         [plates of at least the wall rule's continent size from the first step their weld \
         group's contact share reached {FIRM_CONTACT_SHARE} or its contact length \
         {FIRM_CONTACT_KM:.0} km; contact length = the probe's hit cells, each over its step \
         displacement (at least {LENGTH_MIN_STEP_CELLS} cell), summed over the weld group; \
         group area = cells its plates own; travel and stall as the lines above; {measure}; \
         diagnostic only]",
        a.plates,
        a.travel_km.0,
        a.travel_km.1,
        a.travel_km.2,
        a.over_tail,
        a.time_myr,
        100.0 * a.stalled_share,
        a.first_t_myr,
        a.area_km2 / 1e6,
        a.length_km,
        a.by_size_km.0,
        a.by_size_km.1,
        longest.join(", ")
    );
}

/// Plan 02.6-05's stall split at 60 Myr and at the end.
fn print_stall_split(rows: &[StallSplit]) {
    let at = |t: f64| {
        rows.iter()
            .min_by(|a, b| (a.t_myr - t).abs().total_cmp(&(b.t_myr - t).abs()))
    };
    let row = |r: &StallSplit| {
        format!(
            "{:.0} Myr: stalled {}/{} ({:.0} %), firm collision {} ({:.0} % of the plates), other \
             {} ({:.0} %: in contact below firm {}, drawn slow without contact {}, rest {}), \
             welded {}",
            r.t_myr,
            r.stalled,
            r.plates,
            100.0 * r.stalled as f64 / r.plates.max(1) as f64,
            r.firm,
            100.0 * r.firm as f64 / r.plates.max(1) as f64,
            r.stalled - r.firm,
            100.0 * (r.stalled - r.firm) as f64 / r.plates.max(1) as f64,
            r.contact,
            r.drawn_slow,
            r.other,
            r.welded
        )
    };
    let picks: Vec<String> = [at(60.0), rows.last()]
        .into_iter()
        .flatten()
        .map(row)
        .collect();
    println!(
        "stall split: {} [the speed rule's stalled plates (realised mean speed over the {:.0} Myr \
         window under {:.0} mm/yr, plates owning cells at its end) split by cause: firm collision = \
         weld group's contact share at least {FIRM_CONTACT_SHARE} or contact length at least \
         {FIRM_CONTACT_KM:.0} km in at least half the window's steps; in contact below firm = \
         share or length above 0 as often; drawn slow = drawn speed under {:.0} mm/yr as often, \
         without contact; rest = the others; welded = moving with welded rift halves in at least \
         half the steps, any cause]",
        picks.join("; "),
        RECENT_MOTION_MYR,
        STALLED_MIN_NOMINAL_MM_YR,
        STALLED_MIN_NOMINAL_MM_YR
    );
}

/// Plan 02.6-05's belts on coasts facing open sea, and the stranded-terrane
/// weld estimate.
fn print_coast_belts(c: &CoastBelts) {
    let fully = |p: &tethys_engine::stages::tectonics::history::Partner| {
        p.end_km2 < FULLY_CONSUMED_LEFT * p.first_km2
    };
    let belts: Vec<String> = c
        .belts
        .iter()
        .map(|(cells, km3, p, remnant)| {
            format!(
                "plate {} {} cells {:.0} km3: continent {:.0} km2 at first loss ({:.0} Myr), {:.0} \
                 km2 at the end, lost {:.0} km2 ({:.0} %), remnant {}{}{}{}",
                p.rank,
                cells,
                km3,
                p.first_km2,
                p.first_loss_myr,
                p.end_km2,
                p.lost_km2,
                100.0 * p.lost_km2 / p.first_km2.max(1.0),
                remnant.map_or_else(|| "none".to_owned(), |d| format!("{d:.0} km away")),
                if fully(p) { ", fully consumed" } else { "" },
                if p.first_km2 < MICRO_KM2 {
                    ", microcontinent"
                } else {
                    ""
                },
                if p.rift_child { ", rift sliver" } else { "" }
            )
        })
        .collect();
    println!(
        "coast belts: {} cells, {:.0} km3; within {SUTURE_NEAR_KM:.0} km of a present suture \
         {:.1} %, on the source's own crust {:.1} %; by dominant source: fully consumed {:.1} %, \
         mostly consumed {:.1} %, microcontinent {:.1} %, rift sliver {:.1} %, no source {:.1} % \
         of the volume; belts {}: {} [suture = continental crust of two plates side by side; \
         present land (coarse structural elevation above 0 m) within \
         {OPEN_COAST_BAND_KM:.0} km of an open-sea coast with at least {:.0} km of overlap \
         thickening; dominant source = the plate whose consumed crust placed most of a cell's \
         thickening (weighted majority vote); a belt = a source dominating at least \
         {BELT_MIN_CELLS} such cells; lost = its continental crust consumed by overlaps, over its \
         continental area at its first loss; fully consumed = ends with under {:.0} % of that \
         area; mostly consumed = lost at least {:.0} % of it; microcontinent = under {:.0} km2 \
         then; rift sliver = torn off by a microcontinent rift; remnant = distance from the belt \
         to that plate's nearest present continental crust; diagnostic only]",
        c.cells,
        c.km3,
        100.0 * c.paired_share,
        100.0 * c.own_share,
        100.0 * c.fully_consumed_share,
        100.0 * c.mostly_share,
        100.0 * c.micro_share,
        100.0 * c.sliver_share,
        100.0 * c.unattributed_share,
        c.belts.len(),
        if belts.is_empty() {
            "none".to_owned()
        } else {
            belts.join("; ")
        },
        BELT_PLACED_M / 1000.0,
        100.0 * FULLY_CONSUMED_LEFT,
        100.0 * MOSTLY_CONSUMED,
        MICRO_KM2
    );
    let pts = |km2: f64| 100.0 * km2 / c.domain_km2.max(1.0);
    let land = |km2: f64| 100.0 * km2 / c.land_km2.max(1.0);
    println!(
        "stranded-terrane estimate: {} plates lost crust to overlaps, {} fully consumed; weld \
         when fully consumed, under {:.0} km2: {} plates, {:.0} km2 kept ({:.2} points of the \
         domain, {:.1} % of today's land), {:.1} % of the coast-belt volume; under {:.0} km2: {} \
         plates, {:.0} km2 ({:.2} points, {:.1} %), {:.1} % of the coast-belt volume; weld at \
         first contact, under {:.0} km2: {} plates, {:.0} km2 kept ({:.2} points, {:.1} %), {:.1} \
         % of the coast-belt volume; under {:.0} km2: {} plates, {:.0} km2 ({:.2} points, {:.1} \
         %), {:.1} % of the coast-belt volume [a proposal, not built: a consumed plate under the \
         size would weld onto the overriding plate as land instead; the crust consumed from it is \
         the area it would keep (an upper bound on the land: some would stand below sea level); \
         its share of the coast-belt volume is what would not be built there; domain {:.0} km2, \
         land now {:.0} km2]",
        c.partners,
        c.fully,
        MICRO_KM2,
        c.weld_micro.0,
        c.weld_micro.1,
        pts(c.weld_micro.1),
        land(c.weld_micro.1),
        100.0 * c.weld_micro_belt_share,
        TERRANE_LARGE_KM2,
        c.weld_large.0,
        c.weld_large.1,
        pts(c.weld_large.1),
        land(c.weld_large.1),
        100.0 * c.weld_large_belt_share,
        MICRO_KM2,
        c.weld_first_micro.0,
        c.weld_first_micro.1,
        pts(c.weld_first_micro.1),
        land(c.weld_first_micro.1),
        100.0 * c.weld_first_micro.2,
        TERRANE_LARGE_KM2,
        c.weld_first_large.0,
        c.weld_first_large.1,
        pts(c.weld_first_large.1),
        land(c.weld_first_large.1),
        100.0 * c.weld_first_large.2,
        c.domain_km2,
        c.land_km2
    );
}

/// Plan 02.6-05's consumers: under whose continents the crust went.
fn print_consumption(c: &Consumption) {
    let top: Vec<String> = c
        .top
        .iter()
        .map(|k| {
            format!(
                "plate {} {:.2} M km2 (group {:.2} M km2, continent {:.2} M km2 at {:.0} Myr, \
                 travelled {:.0} km since, contact {:.0} km)",
                k.rank,
                k.consumed_km2 / 1e6,
                k.area_km2 / 1e6,
                k.continental_km2 / 1e6,
                k.first_myr,
                k.travel_km,
                k.mean_length_km
            )
        })
        .collect();
    println!(
        "consumers: {:.2} M km2 under {} plates; the {CONSUMER_LIST} largest take {:.1} %: {}; \
         under weld groups above {:.0} km2 {:.1} %, under continents below {:.0} km2 {:.1} % \
         [the plate whose continent each consumed cell went under; group and continental area at \
         its first consumption; travel = realised displacement from then to the present; \
         contact = mean contact length over the steps in contact; diagnostic only]",
        c.total_km2 / 1e6,
        c.plates,
        100.0 * c.top_share,
        top.join(", "),
        c.drive_km2,
        100.0 * c.large_group_share,
        MICRO_KM2,
        100.0 * c.small_continent_share
    );
}

/// Plan 02.6-06's welds: stranded terranes welded on as land at their first
/// firm contact, and pairs welded into one plate after a stalled firm
/// contact.
fn print_welds(b: &BreatheReport, welds: &[Weld]) {
    let h = &b.history;
    let of = |kind: WeldKind| -> Vec<&Weld> { welds.iter().filter(|w| w.kind == kind).collect() };
    let (terranes, collisions) = (of(WeldKind::Terrane), of(WeldKind::Collision));
    // Adding 0 turns the -0 of an empty sum into 0.
    let sum = |ws: &[&Weld], f: fn(&Weld) -> f64| ws.iter().map(|w| f(w)).sum::<f64>() + 0.0;
    // Terrane welds per 10 Myr of history: count and continent kept, M km2.
    let mut bins: Vec<(usize, f64)> = Vec::new();
    for w in &terranes {
        let k = (w.t_myr / 10.0) as usize;
        if bins.len() <= k {
            bins.resize(k + 1, (0, 0.0));
        }
        bins[k].0 += 1;
        bins[k].1 += w.continental_km2;
    }
    let by_time: Vec<String> = bins
        .iter()
        .enumerate()
        .filter(|(_, b)| b.0 > 0)
        .map(|(k, b)| {
            format!(
                "{}-{} Myr {} ({:.2} M km2)",
                10 * k,
                10 * k + 10,
                b.0,
                b.1 / 1e6
            )
        })
        .collect();
    let mut areas: Vec<f64> = terranes.iter().map(|w| w.continental_km2).collect();
    areas.sort_by(f64::total_cmp);
    let p50 = areas
        .get(areas.len().saturating_sub(1) / 2)
        .copied()
        .unwrap_or(0.0);
    let span = |ws: &[&Weld]| match (ws.first(), ws.last()) {
        (Some(a), Some(z)) => format!("{:.0}-{:.0} Myr", a.t_myr, z.t_myr),
        _ => "none".to_owned(),
    };
    let list: Vec<String> = collisions
        .iter()
        .map(|w| {
            format!(
                "plate {} onto {} at {:.0} Myr (firm from {:.0} Myr, continent {:.2} M km2 onto a \
                 group of {:.2} M km2)",
                w.donor,
                w.receiver,
                w.t_myr,
                w.first_firm_myr,
                w.continental_km2 / 1e6,
                w.receiver_km2 / 1e6
            )
        })
        .collect();
    let off = |v: f64, unit: &str| {
        if v > 0.0 {
            format!("{v} {unit}")
        } else {
            "off".to_owned()
        }
    };
    println!(
        "welds: terrane {}, {} welded, {:.0} km2 of continent kept, p50 {:.0} km2, largest {:.0} \
         km2, {}, by time {}; collision {}, {} welded, {:.0} km2 of continent: {} [a pair counts only after its \
         continents were seen apart (not touching); terrane = at a pair's first firm contact \
         after that, the weld group with less continental crust, if under the threshold, \
         moves its continental cells with their crust onto the overriding plate (the group with \
         more continental crust, ties to the lower plate id; its plate that carried most of the \
         contact), its ocean floor stays on its own plate, and crust consumed from groups under \
         the threshold thickens only to {:.0} km; collision = a pair after its first firm contact \
         whose continents touched in every step since and whose groups both moved under \
         {STALLED_MIN_NOMINAL_MM_YR:.0} mm/yr over the set time: every cell of the group with less \
         continental crust moves onto the other's plate; firm = the pair's own hits pass a \
         contact share of {FIRM_CONTACT_SHARE} or a contact length of {FIRM_CONTACT_KM:.0} km; \
         area = continental cells moved, km2]",
        off(h.terrane_weld_km2, "km2"),
        terranes.len(),
        sum(&terranes, |w| w.continental_km2),
        p50,
        areas.last().copied().unwrap_or(0.0),
        span(&terranes),
        if by_time.is_empty() {
            "none".to_owned()
        } else {
            by_time.join(", ")
        },
        off(h.collision_weld_myr, "Myr"),
        collisions.len(),
        sum(&collisions, |w| w.continental_km2),
        if list.is_empty() {
            "none".to_owned()
        } else {
            list.join("; ")
        },
        TERRANE_SUTURE_M / 1000.0
    );
}

/// Plan 02.6-04's contact diagnoses (proportional rule only).
fn print_contact(b: &BreatheReport) {
    let Some(c) = &b.contact else {
        return;
    };
    print_after_contact("first contact", "above 0", &c.after_contact);
    print_after_contact(
        "firm contact",
        &format!("to {FIRM_CONTACT_SHARE} or more"),
        &c.after_firm_contact,
    );
    print_tail(b, &c.after_firm_length);
    print_stall_split(&c.stall_split);
    print_coast_belts(&c.coast_belts);
    print_consumption(&c.consumption);
    print_welds(b, &c.welds);
    let o = &b.overlap;
    let cell_km2 = b.cell_km * b.cell_km;
    println!(
        "late consumption: {:.0} km2 ({:.1} % of the crust lost to overlap), {:.1} % of its \
         volume [continental crust consumed while either plate of the pair had travelled more \
         than {LATE_TRAVEL_KM:.0} km since its first contact (contact share above 0); \
         diagnostic only]",
        o.late_lost_cells as f64 * cell_km2,
        100.0 * o.late_lost_cells as f64 / (o.lost_cells.max(1)) as f64,
        100.0 * o.late_lost_m_cells / o.lost_m_cells.max(f64::MIN_POSITIVE)
    );
    let p = &c.placement;
    println!(
        "thickening placement: {:.1} % of the volume within {NEAR_CONTACT_KM:.0} km of its \
         contact, distance p50 {:.0} km, p90 {:.0} km, max {:.0} km; present cells hold {:.1} % \
         of it; on open-sea coast cells {:.2} %, on land within {OPEN_COAST_BAND_KM:.0} km of an \
         open-sea coast {:.1} %; open-sea coast cells {}, {:.1} % above {HIGH_M:.0} m, their \
         placed volume {:.1} % from beyond {NEAR_CONTACT_KM:.0} km; land within \
         {OPEN_COAST_BAND_KM:.0} km of open-sea coast {:.1} % above {HIGH_M:.0} m, {:.1} % from \
         beyond; all land above {HIGH_M:.0} m: {:.1} % of its placed volume from beyond [overlap \
         thickening placed over the history by distance from the consumed cell that produced it, \
         volume-weighted; open-sea coast = land above sea (coarse structural elevation above 0 \
         m) with a non-land 4-neighbour whose nearest other continent is at least \
         {OPEN_SEA_KM:.0} km away across the water; placed volume carried by the present cells, \
         before relaxation; diagnostic only]",
        100.0 * p.near_share,
        p.distance_km.0,
        p.distance_km.1,
        p.distance_km.2,
        100.0 * p.present_share,
        100.0 * p.open_coast_share,
        100.0 * p.open_band_share,
        p.open_coast_cells,
        100.0 * p.open_coast_high,
        100.0 * p.open_coast_high_far,
        100.0 * p.open_band_high,
        100.0 * p.open_band_high_far,
        100.0 * p.high_far
    );
}

/// Where the land ends up against the far seam, and the land-above-sea
/// continents the cut counts (DEC-P25-07).
fn print_far_seam(b: &BreatheReport) {
    let f = &b.far_seam;
    let rings = |shares: &[f64; 4]| {
        let mut from = 0.0;
        let mut parts = Vec::new();
        for (k, &share) in shares.iter().enumerate() {
            let to = SEAM_RING_EDGES[k];
            parts.push(format!("{from:.2}-{to:.2} {:.1} %", 100.0 * share));
            from = to;
        }
        parts.join(", ")
    };
    println!(
        "far seam: land {} (domain {:.1} %, far-seam ring over domain {:.2}); continental crust \
         {} (domain {:.1} %, far-seam ring over domain {:.2}); continental plates ending in the \
         far-seam ring {} of {} ({} moving, {} stalled; {} stalled anywhere) [share of each \
         ring's cells; rings by the larger wrapped axis offset from the nearest dispersal centre \
         (the supercontinent's centre, or each starting landmass's) over half the domain side, \
         the last ring (0.75-1.00) along the seam lines opposite it (with several centres the \
         ground farthest from all); land = coarse structural elevation above \
         0 m on the {:.1} km cells (isostasy, flexure, dynamic topography; no swell, no border \
         taper); plates: those owning continental crust at the end, placed at the wrapped \
         centroid of that crust; stalled: realised mean speed under {:.0} mm/yr over the last \
         {:.0} Myr window]",
        rings(&f.land),
        100.0 * f.land_mean,
        f.land_pileup(),
        rings(&f.crust),
        100.0 * f.crust_mean,
        f.crust_pileup(),
        f.far_moving + f.far_stalled,
        f.plates,
        f.far_moving,
        f.far_stalled,
        f.stalled,
        b.cell_km,
        STALLED_MIN_NOMINAL_MM_YR,
        RECENT_MOTION_MYR
    );
    let filter = format!(
        "land above sea level (coarse structural elevation above 0 m, as on the far-seam line) \
         on the {:.1} km cells; continent at least {CONTINENT_KM2:.0} km2, 4-connected",
        b.cell_km
    );
    for (name, l, scope) in [
        ("whole domain", &b.sea_domain, "the whole wrapped domain"),
        (
            "playable square",
            &b.sea_playable,
            "the playable square, nothing measured across the wrap",
        ),
    ] {
        println!(
            "land above sea ({name}): {} continents, largest {:.0} % of the land, {}; sea gap \
             median {} km, worst {} km [{filter}, {scope}; sea gap as on the sea-gap lines]",
            l.continents,
            100.0 * l.largest_share,
            if l.is_breakup() {
                "broken up"
            } else {
                "not broken up"
            },
            km(l.gap.median_km),
            km(l.gap.worst_km)
        );
    }
}

fn print_breathe(b: &BreatheReport) {
    let cell = format!("on the {:.1} km coarse cells", b.cell_km);
    let scopes = [
        (
            "whole domain",
            &b.domain,
            format!(
                "continental crust of the history {cell} of the whole wrapped domain, 4-connected across the wrap"
            ),
        ),
        (
            "playable square",
            &b.playable,
            format!(
                "continental crust of the history {cell} inside the playable square, cut at its edge, nothing measured across the wrap"
            ),
        ),
    ];
    for (name, l, filter) in &scopes {
        println!(
            "breakup ({name}): {} continents, largest {:.0} % of the land, {} [{filter}; continent at \
             least {CONTINENT_KM2:.0} km2; broken up: at least {BREAKUP_MIN_CONTINENTS} continents \
             with the largest under {:.0} % of the land]",
            l.continents,
            100.0 * l.largest_share,
            if l.is_breakup() {
                "broken up"
            } else {
                "not broken up"
            },
            100.0 * BREAKUP_LARGEST_SHARE
        );
    }
    for (name, l, filter) in &scopes {
        println!(
            "sea gap ({name}): median {} km, worst {} km over {} continents; each continent's \
             smallest gap {} km [{filter}; every cell takes its nearest continent (wrapped \
             feature transform); neighbours where those regions touch; gap = least dist_to_A + \
             dist_to_B over touching cells; median over continents of each one's smallest gap, \
             worst = the smallest]",
            km(l.gap.median_km),
            km(l.gap.worst_km),
            l.gap.continents,
            l.gap
                .smallest_km
                .iter()
                .map(|g| format!("{g:.0}"))
                .collect::<Vec<_>>()
                .join(", ")
        );
    }
    for (name, s, filter) in [
        (
            "playable square",
            &b.spread_playable,
            "the playable square chosen by the cut",
        ),
        (
            "planned window",
            &b.spread_planned,
            "a square of the playable side around the planned centre (planned_centre)",
        ),
    ] {
        println!(
            "land spread ({name}): middle {:.1} %, rim {:.1} %, ratio {:.2} [continental crust \
             {cell} in {filter}; middle = central square of half its area, rim = the rest]",
            100.0 * s.middle,
            100.0 * s.rim,
            s.ratio()
        );
    }
    for (name, l, filter) in &scopes {
        match &l.coast {
            Some(c) => println!(
                "coast facing open sea ({name}): {:.0} % of {} coast cells; distance to the \
                 nearest other continent p10 {} km, median {} km [{filter}; coast = continent \
                 cells with a 4-neighbour that is not continental crust; open = nearest cell of \
                 another continent at least {OPEN_SEA_KM:.0} km away across water (straight \
                 line, centre to centre less one cell)]",
                100.0 * c.open_share,
                c.coast_cells,
                km(c.p10_km),
                km(c.median_km)
            ),
            None => println!("coast facing open sea ({name}): no continental coast [{filter}]"),
        }
    }
    let over_time = |pick: fn(&SpeedWindow) -> usize| {
        let list: Vec<String> = b
            .windows
            .iter()
            .map(|w| {
                format!(
                    "{:.0} Myr {}/{} ({:.0} %)",
                    w.t_myr,
                    pick(w),
                    w.plates,
                    100.0 * pick(w) as f64 / w.plates.max(1) as f64
                )
            })
            .collect();
        if list.is_empty() {
            "none".to_owned()
        } else {
            list.join(", ")
        }
    };
    println!(
        "stalled by speed over time: {} [per {RECENT_MOTION_MYR:.0} Myr window, the last ending at \
         the present: plates owning cells at its end whose realised mean speed over it is under \
         {STALLED_MIN_NOMINAL_MM_YR:.0} mm/yr]",
        over_time(|w| w.stalled)
    );
    println!(
        "slowed over time: {} [per {RECENT_MOTION_MYR:.0} Myr window: realised mean speed under \
         {:.0} % of the plate's best window mean up to then; plates owning cells at its end]",
        over_time(|w| w.slowed),
        100.0 * STALLED_WALL_SCALE
    );
    match &b.speeds {
        Some(s) => println!(
            "plate speeds: last {RECENT_MOTION_MYR:.0} Myr fastest {:.1}, median {:.1} mm/yr, {} of \
             {} in band; best {RECENT_MOTION_MYR:.0} Myr fastest {:.1}, median {:.1} mm/yr, {} of \
             {} in band [realised window mean speeds of the plates owning cells at the end; band \
             {:.0}-{:.0} mm/yr]",
            s.last_fastest,
            s.last_median,
            s.last_in_band,
            s.plates,
            s.best_fastest,
            s.best_median,
            s.best_in_band,
            s.plates,
            SPEED_BAND_MM_YR.0,
            SPEED_BAND_MM_YR.1
        ),
        None => println!("plate speeds: no full window [realised window mean speeds]"),
    }
    print_bars(b);
    print_late(b);
    let bins = |d: &[usize; 5]| {
        let mut parts = Vec::new();
        let mut from = 0.0;
        for (k, &count) in d.iter().enumerate() {
            match ONSET_DISTANCE_EDGES.get(k) {
                Some(&to) => parts.push(format!("{from:.2}-{to:.2} {count}")),
                None => parts.push(format!("over {from:.2} {count}")),
            }
            from = ONSET_DISTANCE_EDGES.get(k).copied().unwrap_or(from);
        }
        parts.join(", ")
    };
    let phases: Vec<String> = ["dispersal", "convergence"]
        .iter()
        .zip(&b.onsets.phases)
        .map(|(name, p)| {
            format!(
                "{name} {}: welded {}, wrapped meeting {}, direct {}, not closing {}, unclassified \
                 {}; distance {}; inside the planned window {}",
                p.count,
                p.welded,
                p.wrapped,
                p.direct,
                p.not_closing,
                p.unclassified,
                bins(&p.distance),
                p.in_window
            )
        })
        .collect();
    println!(
        "stall onsets by phase and position: {} [onsets by the history's phase at the step; \
         welded: stalled with its welded partner, no blocking cell of its own; else classed by the \
         plate whose continent covers most blocking cells: wrapped meeting = their relative \
         velocity closes along the shortest wrapped line between their continental centroids \
         and that line crosses the seam opposite the supercontinent's centre; direct = closing \
         the short way, not across it; not closing = otherwise; distance of the contact (the \
         plate's centroid when welded) from the supercontinent's centre as a share of half the \
         domain side; inside: the contact inside a square of the playable side around the \
         planned centre]",
        phases.join("; ")
    );
    let times: Vec<String> = b
        .onsets
        .by_time
        .iter()
        .filter(|(_, n, _)| *n > 0)
        .map(|(t, n, w)| format!("{:.0}-{t:.0} Myr {n} ({w} wrapped)", t - ONSET_BIN_MYR))
        .collect();
    println!(
        "stall onsets over time: {} [onsets per {ONSET_BIN_MYR:.0} Myr from the start of the \
         history, with the wrapped meetings among them; empty bins left out]",
        if times.is_empty() {
            "none".to_owned()
        } else {
            times.join(", ")
        }
    );
    match &b.convergence {
        Some(c) => println!(
            "convergence move: from {:.0} to {:.0} Myr; continental plates moving as it began {} \
             of {}; present continental crust travelled {:.0} km on average during it; the planned \
             window's continental crust shifted its centroid {} km, continental share {:.1} % then, \
             {:.1} % now [moving: realised mean speed at least {STALLED_MIN_NOMINAL_MM_YR:.0} \
             mm/yr in the last full window before convergence; travel: each plate's path during \
             convergence weighted by its present continental cells; planned window: a square of \
             the playable side around the planned centre]",
            c.start_myr,
            c.end_myr,
            c.moving,
            c.plates,
            c.mean_travel_km,
            km(c.window_shift_km),
            100.0 * c.window_land.0,
            100.0 * c.window_land.1
        ),
        None => println!("convergence move: none [the history never converges]"),
    }
}

/// Plan 02.6-07's lines: the late reorganisation's draw, the present pair
/// mix and its spread, and the belts still active at the present.
fn print_late(b: &BreatheReport) {
    let h = &b.history;
    match (&b.late, h.late_in_force()) {
        (Some(d), _) => {
            let mut extra = String::new();
            if !d.centres.is_empty() {
                let at: Vec<String> = d
                    .centres
                    .iter()
                    .map(|c| format!("({:.0}, {:.0})", c.0, c.1))
                    .collect();
                extra.push_str(&format!(
                    "; centres {} at domain cells {} (at least {:.2} of the side apart)",
                    d.centres.len(),
                    at.join(", "),
                    CENTRES_APART
                ));
            }
            let assigned: f64 = d.mix_assigned.iter().sum();
            if assigned > 0.0 {
                let solved: f64 = d.mix_solved.iter().sum::<f64>().max(1.0);
                extra.push_str(&format!(
                    "; boundary mix assigned {:.0} / {:.0} / {:.0} %, solved {:.0} / {:.0} / {:.0} % \
                     (target {:.0} / {:.0} / {:.0} %, {MIX_MM_YR:.0} mm/yr asked of each pair)",
                    100.0 * d.mix_assigned[0] / assigned,
                    100.0 * d.mix_assigned[1] / assigned,
                    100.0 * d.mix_assigned[2] / assigned,
                    100.0 * d.mix_solved[0] / solved,
                    100.0 * d.mix_solved[1] / solved,
                    100.0 * d.mix_solved[2] / solved,
                    100.0 * MIX_TARGET[0],
                    100.0 * MIX_TARGET[1],
                    100.0 * MIX_TARGET[2]
                ));
            }
            println!(
                "late step: {:?} at {:.1} Myr ({:.0} Myr before the present){extra} [history.late; \
                 every plate's motion drawn once at that step from the seed and the world then, kept \
                 to the present; no attractor phase; boundary mix as converging / diverging / \
                 sliding by boundary length at the step]",
                h.late_in_force(),
                d.start_myr,
                h.late_myr
            );
        }
        (None, Late::Attractors) => println!(
            "late step: none, today's attractors from the end of dispersal [history.late = \
             attractors]"
        ),
        (None, Late::None) => println!(
            "late step: none, dispersal and free drift run to the present [history.late = none]"
        ),
        (None, late) => println!(
            "late step: {late:?} not drawn (the history is shorter than history.late_myr) \
             [history.late]"
        ),
    }
    let m = &b.pair_mix;
    let fmt = |l: &[f64; 4]| {
        let s = PairMix::shares(l);
        format!(
            "{:.0} / {:.0} / {:.0} % (still {:.0} %) of {:.0} km",
            100.0 * s[0],
            100.0 * s[1],
            100.0 * s[2],
            100.0 * s[3],
            l.iter().sum::<f64>()
        )
    };
    let quarters = |q: &[[f64; 4]; 4]| {
        ["NW", "NE", "SW", "SE"]
            .iter()
            .zip(q)
            .map(|(name, l)| format!("{name} {}", fmt(l)))
            .collect::<Vec<_>>()
            .join("; ")
    };
    // Spread: each class's lowest and highest share over the playable
    // square's quarters.
    let spread: Vec<String> = ["converging", "diverging", "sliding"]
        .iter()
        .enumerate()
        .map(|(k, name)| {
            let shares: Vec<f64> = m
                .playable_quarters
                .iter()
                .map(|l| PairMix::shares(l)[k])
                .collect();
            let lo = shares.iter().copied().fold(f64::INFINITY, f64::min);
            let hi = shares.iter().copied().fold(0.0, f64::max);
            let present = shares.iter().filter(|&&v| v >= 0.1).count();
            format!(
                "{name} {:.0}-{:.0} %, at least 10 % in {present} of 4",
                100.0 * lo,
                100.0 * hi
            )
        })
        .collect();
    println!(
        "pair mix: domain {}; playable square {}; spread over the playable quarters: {} [present \
         plate boundaries as converging / diverging / sliding by length; relative velocity \
         across each 4.8 km cell edge from each plate's nominal motion at the end times its \
         realised share over the last {RECENT_MOTION_MYR:.0} Myr window; sliding = within \
         {SLIDE_DEG:.0} degrees of the boundary line (a third of the directions each), else \
         converging or diverging by the sign across it; still = relative speed under \
         {STILL_MM_YR:.0} mm/yr; boundary normal from a 7 x 7 cell window; quarters split at the \
         playable square's centre lines]",
        fmt(&m.domain),
        fmt(&m.playable),
        spread.join("; ")
    );
    println!(
        "pair mix by quarter: playable square {}; domain {} [the same per quarter, 0 NW 1 NE 2 SW \
         3 SE; the domain's quarters split at the playable square's centre lines and the lines \
         opposite, each holding one quarter of the square]",
        quarters(&m.playable_quarters),
        quarters(&m.domain_quarters)
    );
    match &b.active_belts {
        Some(a) => println!(
            "active belts: {:.1} % of the belt volume active ({:.0} of {:.0} km3, {} of {} cells), \
             relict {:.1} %; playable square {:.1} % active ({:.0} of {:.0} km3); {} pairs still \
             consuming [belt = present continental crust with at least {:.0} km of overlap \
             thickening; active = its plate and the plate whose consumed crust placed most of its \
             thickening still consumed crust between them in the last {RECENT_MOTION_MYR:.0} Myr \
             window (converging continental contact at the present), relict otherwise; belt \
             length not measured]",
            100.0 * ratio(a.active_km3, a.km3),
            a.active_km3,
            a.km3,
            a.active_cells,
            a.cells,
            100.0 * (1.0 - ratio(a.active_km3, a.km3)),
            100.0 * ratio(a.playable_active_km3, a.playable_km3),
            a.playable_active_km3,
            a.playable_km3,
            a.pairs,
            BELT_PLACED_M / 1000.0
        ),
        None => println!(
            "active belts: not measured (the legacy contact rule logs no overlap thickening)"
        ),
    }
}

fn ratio(a: f64, b: f64) -> f64 {
    if b > 0.0 { a / b } else { 0.0 }
}

/// DEC-P25-10's motion bars: the stall bars count only stalls without a
/// firm collision, firm-collision stalls stand as their own number with no
/// ceiling, and the motion band is 10-100 mm/yr with 20-100 beside it.
fn print_bars(b: &BreatheReport) {
    let split = b.contact.as_ref().map(|c| &c.stall_split[..]);
    let bars = stall_bars(&b.windows, split);
    let met = |ok: bool| if ok { "met" } else { "missed" };
    let firm_filter = format!(
        "firm collision = weld group's contact share at least {FIRM_CONTACT_SHARE} or contact \
         length at least {FIRM_CONTACT_KM:.0} km in at least half the window's steps"
    );
    let stall_rule = format!(
        "stalled = realised mean speed over the {RECENT_MOTION_MYR:.0} Myr window under \
         {STALLED_MIN_NOMINAL_MM_YR:.0} mm/yr, plates owning cells at its end; windows: the one \
         ending nearest {STALL_BAR_AT_MYR:.0} Myr and the last"
    );
    let line: Vec<String> = bars
        .iter()
        .map(|r| {
            format!(
                "{:.0} Myr {}/{} ({:.0} %) under {:.0} %: {}; all stalls {} ({:.0} %)",
                r.t_myr,
                r.non_firm(),
                r.plates,
                100.0 * r.share(r.non_firm()),
                100.0 * r.bar,
                met(r.met()),
                r.stalled,
                100.0 * r.share(r.stalled)
            )
        })
        .collect();
    let legacy = split.is_none();
    println!(
        "stall bars: {} [stalls without a firm collision over the plates (DEC-P25-10); {stall_rule}; \
         {firm_filter}; {}; all stalls = the old count, firm collisions included, for comparison]",
        if line.is_empty() {
            "no full window".to_owned()
        } else {
            line.join("; ")
        },
        if legacy {
            "the legacy contact rule logs no contact, so every stall counts"
        } else {
            "from the stall split"
        }
    );
    let firm: Vec<String> = bars
        .iter()
        .filter_map(|r| {
            r.firm.map(|f| {
                format!(
                    "{:.0} Myr {f}/{} ({:.0} %)",
                    r.t_myr,
                    r.plates,
                    100.0 * r.share(f)
                )
            })
        })
        .collect();
    println!(
        "firm-collision stalls: {} [stalled plates in a firm collision over the plates, no \
         ceiling (DEC-P25-10); {stall_rule}; {firm_filter}]",
        if legacy {
            "not measured (the legacy contact rule logs no contact)".to_owned()
        } else if firm.is_empty() {
            "no full window".to_owned()
        } else {
            firm.join("; ")
        }
    );
    let speed_rule = format!(
        "realised mean speed over the last {RECENT_MOTION_MYR:.0} Myr window of the plates owning \
         cells at the end"
    );
    match (&b.motion, &b.speeds) {
        (Some(m), _) => {
            let all = |k: usize| 100.0 * k as f64 / m.plates.max(1) as f64;
            println!(
                "motion bar: {} of {} plates not in a firm collision at {:.0}-{:.0} mm/yr ({:.0} %), \
                 at least {:.0} %: {}; all plates at {:.0}-{:.0} mm/yr {} of {} ({:.0} %), at \
                 {:.0}-{:.0} mm/yr {} ({:.0} %) [{speed_rule}; the bar counts only the plates not \
                 in a firm collision over that window (DEC-P25-13), {firm_filter}; the all-plates \
                 readings are the old ones, for comparison]",
                m.free_in_band,
                m.free,
                MOTION_BAND_MM_YR.0,
                MOTION_BAND_MM_YR.1,
                100.0 * m.free_share(),
                100.0 * MOTION_BAR_SHARE,
                met(m.met()),
                MOTION_BAND_MM_YR.0,
                MOTION_BAND_MM_YR.1,
                m.all_in_band,
                m.plates,
                all(m.all_in_band),
                SPEED_BAND_MM_YR.0,
                SPEED_BAND_MM_YR.1,
                m.all_in_speed_band,
                all(m.all_in_speed_band),
            );
            println!(
                "firm-collision guard: {} of {} plates in a firm collision at the end ({:.0} %), \
                 about {:.0} % or less at the median over the seeds [the plates owning cells at the \
                 end; {firm_filter}, over the last {RECENT_MOTION_MYR:.0} Myr window, stalled or \
                 not; per seed, the verdict over the seeds is the read-out's (DEC-P25-13)]",
                m.firm,
                m.plates,
                100.0 * m.firm_share(),
                100.0 * FIRM_GUARD_SHARE
            );
        }
        (None, Some(s)) => {
            let share = |k: usize| k as f64 / s.plates.max(1) as f64;
            println!(
                "motion bar: {} of {} plates at {:.0}-{:.0} mm/yr ({:.0} %), at least {:.0} %: {}; \
                 at {:.0}-{:.0} mm/yr {} ({:.0} %) [{speed_rule}; the legacy contact rule logs no \
                 contact, so every plate counts; the bar's band is {:.0}-{:.0} mm/yr (DEC-P25-10), \
                 the old {:.0}-{:.0} beside it]",
                s.last_in_motion_band,
                s.plates,
                MOTION_BAND_MM_YR.0,
                MOTION_BAND_MM_YR.1,
                100.0 * share(s.last_in_motion_band),
                100.0 * MOTION_BAR_SHARE,
                met(share(s.last_in_motion_band) >= MOTION_BAR_SHARE),
                SPEED_BAND_MM_YR.0,
                SPEED_BAND_MM_YR.1,
                s.last_in_band,
                100.0 * share(s.last_in_band),
                MOTION_BAND_MM_YR.0,
                MOTION_BAND_MM_YR.1,
                SPEED_BAND_MM_YR.0,
                SPEED_BAND_MM_YR.1
            );
            println!(
                "firm-collision guard: not measured (the legacy contact rule logs no contact)"
            );
        }
        (None, None) => {
            println!("motion bar: no full window [realised window mean speeds]");
            println!("firm-collision guard: not measured (no full window)");
        }
    }
}

/// `tethys check-determinism --world`: builds the world's regions in two
/// orders and worker counts under OUT/determinism-world-SEED/ and compares
/// every file; the trees are removed on success and kept on failure.
pub fn check_world(
    seed: u64,
    out: &Path,
    workers: usize,
    only: &[(u32, u32)],
    overrides: &OverrideArgs,
) -> ExitCode {
    let overrides = match build_overrides(overrides) {
        Ok(o) => o,
        Err(message) => {
            eprintln!("error: {message}");
            return ExitCode::FAILURE;
        }
    };
    set_threads(0, workers);
    // Only this integer-named directory below --out is ever removed.
    let work = out.join(format!("determinism-world-{seed}"));
    let selection = (!only.is_empty()).then_some(only);
    let report =
        match check_world_determinism(seed, &overrides, &work, workers, selection, &print_event) {
            Ok(report) => report,
            Err(e) => {
                eprintln!("error: {e}");
                eprintln!("trees kept for inspection in {}", work.display());
                return ExitCode::FAILURE;
            }
        };
    for (label, _) in &report.trees {
        println!("tree: {label}");
    }
    println!("regions built per tree: {}", report.regions_built);
    println!("files per tree: {}", report.files_per_tree);
    for d in &report.differences {
        println!("difference: {} {} ({})", d.tree, d.path, d.kind);
    }
    println!("differences: {}", report.differences.len());
    if report.differences.is_empty() {
        if let Err(e) = std::fs::remove_dir_all(&work) {
            eprintln!("warning: cannot remove {}: {e}", work.display());
        }
        ExitCode::SUCCESS
    } else {
        eprintln!("trees kept for inspection in {}", work.display());
        ExitCode::FAILURE
    }
}
