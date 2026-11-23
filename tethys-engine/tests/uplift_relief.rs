//! Elevation from crust, uplift rate and relief (ENG-07, ROADMAP criterion 5 as
//! restated by D-12): high ground stands on thickened crust, survives zero noise
//! bit for bit, moves with tectonics and uplift parameters and is never placed by
//! noise; a relief-only change restarts from the relief stage; the ocean ring
//! holds on the final height. Criterion 5 is also checked through
//! `report::report` on the seeds and sizes the 01.2 survey and verifier saw fail.

use std::path::PathBuf;

use tethys_engine::mapfile::{self, LayerData};
use tethys_engine::params::Overrides;
use tethys_engine::pipeline::{Request, Run, StageRecord, generate};
use tethys_engine::report;
use tethys_engine::stages::PIPELINE;
use tethys_engine::stages::crust::{CrustParams, edge_fade_m_for};
use tethys_engine::stages::relief::ReliefParams;
use tethys_engine::stages::tectonics::TectonicsParams;

/// Pins the continent to 8192 blocks (512 cells of 400 m), inside the default range.
const SIZE_8192: &str = r#""world":{"size_min_blocks":8192,"size_max_blocks":8192,"metres_per_block":25,"blocks_per_cell":16}"#;
/// Pins the continent to 32768 blocks (2048 cells of 400 m); release only (D-17).
const SIZE_32768: &str = r#""world":{"size_min_blocks":32768,"size_max_blocks":32768,"metres_per_block":25,"blocks_per_cell":16}"#;

fn fresh_dir(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("uplift_relief")
        .join(name);
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

/// Override document: the `size` world section plus `extra` sections (may be empty).
fn sized(size: &str, extra: &str) -> Overrides {
    let json = if extra.is_empty() {
        format!("{{{size}}}")
    } else {
        format!("{{{size},{extra}}}")
    };
    Overrides::from_json_bytes(json.as_bytes()).expect("valid override document")
}

fn at_8192(extra: &str) -> Overrides {
    sized(SIZE_8192, extra)
}

fn at_32768(extra: &str) -> Overrides {
    sized(SIZE_32768, extra)
}

fn generate_at(seed: u64, k: (i32, i32), overrides: &Overrides, out: &PathBuf) -> Run {
    let req = Request {
        seed,
        k,
        overrides,
        out_dir: out,
        through: None,
        no_cache: false,
    };
    generate(&req).expect("generate succeeds")
}

fn stage<'a>(run: &'a Run, name: &str) -> &'a StageRecord {
    run.stages
        .iter()
        .find(|s| s.name == name)
        .unwrap_or_else(|| panic!("stage {name} ran"))
}

fn f32_layer(run: &Run, stage_name: &str, layer: &str) -> Vec<f32> {
    let file = mapfile::read(&stage(run, stage_name).path).expect("map file reads");
    match file
        .layers
        .into_iter()
        .find(|l| l.name == layer)
        .map(|l| l.data)
    {
        Some(LayerData::F32(v)) => v,
        _ => panic!("{stage_name}/{layer} is an f32 layer"),
    }
}

fn u8_layer(run: &Run, stage_name: &str, layer: &str) -> Vec<u8> {
    let file = mapfile::read(&stage(run, stage_name).path).expect("map file reads");
    match file
        .layers
        .into_iter()
        .find(|l| l.name == layer)
        .map(|l| l.data)
    {
        Some(LayerData::U8(v)) => v,
        _ => panic!("{stage_name}/{layer} is a u8 layer"),
    }
}

fn max(values: &[f32]) -> f32 {
    values.iter().copied().fold(f32::NEG_INFINITY, f32::max)
}

/// `tectonics/orogeny_type` codes.
const COLLISION: u8 = 1;
const ARC: u8 = 2;
const RIFT: u8 = 3;
const STRIKE_SLIP: u8 = 4;
const TERRANE: u8 = 5;
const RETRO_ARC: u8 = 6;
/// `tectonics/boundary_type` code of a transform boundary.
const TRANSFORM: u8 = 3;

/// Cells on the straight line through cell `start` in direction `deg` (degrees
/// from +x toward +z), nearest-cell sampled one cell apart, in order, as far as
/// `max_steps` either way while `keep` holds.
fn transect(
    start: usize,
    w: usize,
    deg: f64,
    max_steps: i64,
    keep: impl Fn(usize) -> bool,
) -> Vec<usize> {
    let (c, s) = (libm::cos(deg.to_radians()), libm::sin(deg.to_radians()));
    let (x0, z0) = ((start % w) as f64 + 0.5, (start / w) as f64 + 0.5);
    let cell = |t: i64| {
        let (x, z) = (x0 + t as f64 * c, z0 + t as f64 * s);
        let inside = x >= 0.0 && z >= 0.0 && x < w as f64 && z < w as f64;
        let j = z as usize * w + x as usize;
        (inside && keep(j)).then_some(j)
    };
    let mut back: Vec<usize> = (1..=max_steps).map_while(|t| cell(-t)).collect();
    back.reverse();
    back.push(start);
    back.extend((1..=max_steps).map_while(cell));
    back
}

/// Indices of the ridge maxima of a transect: the largest value within 3
/// samples either way, rising from the previous sample and at least 5 percent
/// above the lowest value within 6 samples (so roughness on a flat top is not a
/// ridge).
fn ridge_maxima(v: &[f32]) -> Vec<usize> {
    let n = v.len();
    (1..n.saturating_sub(1))
        .filter(|&i| {
            let near = &v[i.saturating_sub(3)..(i + 4).min(n)];
            let wide = &v[i.saturating_sub(6)..(i + 7).min(n)];
            let top = near.iter().copied().fold(f32::MIN, f32::max);
            let low = wide.iter().copied().fold(f32::MAX, f32::min);
            v[i] == top && v[i] > v[i - 1] && v[i] - low > 0.05 * v[i]
        })
        .collect()
}

/// D-04: fold-thrust trains cross collision belts. Seed 2 has the largest
/// active collision of seeds 1-8 at 16k (plan 05). On transects normal to
/// `fold_dir` through strained young collision cells (at least 30 km of
/// collision cells), the uplift rate over its running mean has at least 3
/// ridge maxima, and the
/// median spacing between maxima is a fold wavelength (3.5-7.5 km).
#[test]
#[cfg_attr(debug_assertions, ignore = "16k continents run in release (D-17)")]
fn fold_trains_cross_collision_belts_at_fold_spacing() {
    let out = fresh_dir("fold-trains");
    let run = generate_at(2, (0, 0), &at_32768(""), &out);
    let (w, mpc) = (
        run.continent.width_cells as usize,
        run.continent.metres_per_cell,
    );
    let orogeny = u8_layer(&run, "tectonics", "orogeny_type");
    let age = f32_layer(&run, "tectonics", "orogeny_age");
    let fold = f32_layer(&run, "tectonics", "fold_dir");
    let strain = f32_layer(&run, "tectonics", "strain");
    let rate = f32_layer(&run, "uplift", "uplift_rate");
    let in_belt = |j: usize| orogeny[j] == COLLISION || orogeny[j] == TERRANE;
    let min_cells = (30_000.0 / mpc) as usize;
    let mut spacings = Vec::new();
    let mut transects = 0;
    for i in (0..orogeny.len()).step_by(997) {
        if !(in_belt(i) && strain[i] > 0.5 && age[i] < 50.0) {
            continue;
        }
        let cells = transect(i, w, f64::from(fold[i]) + 90.0, 100, in_belt);
        if cells.len() < min_cells {
            continue;
        }
        // Ridges ride on the belt's rate envelope, which is steep across a
        // compressed belt (2026-11-20), so they are counted on the rate relative
        // to its running mean over about one fold wavelength.
        let raw: Vec<f32> = cells.iter().map(|&j| rate[j]).collect();
        let half = (2500.0 / mpc) as usize;
        let profile: Vec<f32> = (0..raw.len())
            .map(|k| {
                let window = &raw[k.saturating_sub(half)..(k + half + 1).min(raw.len())];
                let mean = window.iter().sum::<f32>() / window.len() as f32;
                if mean > 0.0 { raw[k] / mean } else { 1.0 }
            })
            .collect();
        let maxima = ridge_maxima(&profile);
        assert!(
            maxima.len() >= 3,
            "transect at cell {i}: {} maxima",
            maxima.len()
        );
        spacings.extend(maxima.windows(2).map(|m| (m[1] - m[0]) as f64 * mpc));
        transects += 1;
    }
    spacings.sort_by(f64::total_cmp);
    let median = spacings[spacings.len() / 2];
    println!(
        "seed 2: {transects} transects, {} spacings, median {median} m",
        spacings.len()
    );
    assert!(transects >= 100, "only {transects} transects");
    assert!(
        (3500.0..=7500.0).contains(&median),
        "median spacing {median} m"
    );
}

/// Fold-relief ridge maxima on transects normal to `fold_dir` through strained
/// retro-arc fold-thrust cells (strain at least 0.1, the most strained third
/// or so of them), each across at least 30 km of retro-arc cells: each
/// transect's start cell and maxima (sample indices, one cell apart). The
/// layer's amplitude follows strain, which is low on retro-arc belts, so each
/// transect is scaled by its largest |value| and shifted by 1 (into 0..=2)
/// before maxima are found.
fn retro_arc_fold_maxima(run: &Run) -> Vec<(usize, Vec<usize>)> {
    let (w, mpc) = (
        run.continent.width_cells as usize,
        run.continent.metres_per_cell,
    );
    let orogeny = u8_layer(run, "tectonics", "orogeny_type");
    let fold = f32_layer(run, "tectonics", "fold_dir");
    let strain = f32_layer(run, "tectonics", "strain");
    let relief = f32_layer(run, "uplift", "fold_relief");
    let in_belt = |j: usize| orogeny[j] == RETRO_ARC;
    let min_cells = (30_000.0 / mpc) as usize;
    let mut transects = Vec::new();
    for i in (0..orogeny.len()).step_by(499) {
        if !(in_belt(i) && strain[i] >= 0.1) {
            continue;
        }
        let cells = transect(i, w, f64::from(fold[i]) + 90.0, 100, in_belt);
        if cells.len() < min_cells {
            continue;
        }
        let peak = cells.iter().map(|&j| relief[j].abs()).fold(0.0, f32::max);
        if peak == 0.0 {
            continue;
        }
        let profile: Vec<f32> = cells.iter().map(|&j| 1.0 + relief[j] / peak).collect();
        transects.push((i, ridge_maxima(&profile)));
    }
    transects
}

/// Median spacing, in metres, between neighbouring maxima over all transects.
fn median_spacing(transects: &[(usize, Vec<usize>)], mpc: f64) -> f64 {
    let mut spacings: Vec<f64> = transects
        .iter()
        .flat_map(|(_, maxima)| maxima.windows(2).map(|m| (m[1] - m[0]) as f64 * mpc))
        .collect();
    assert!(!spacings.is_empty(), "no ridge spacings");
    spacings.sort_by(f64::total_cmp);
    spacings[spacings.len() / 2]
}

/// Seed whose 16k continent carries the most strained retro-arc fold-thrust
/// belts of seeds 1-8 (strain 0.31 at the 90th percentile, 2026-11-23).
const RETRO_ARC_SEED: u64 = 3;

/// Fold trains enter height through `uplift/fold_relief`, retro-arc belts
/// included: on transects normal to `fold_dir` across strained retro-arc cells,
/// the layer has at least 3 ridge maxima and their median spacing is a fold
/// wavelength (3.5-7.5 km).
#[test]
#[cfg_attr(debug_assertions, ignore = "16k continents run in release (D-17)")]
fn fold_relief_crosses_retro_arc_belts_at_fold_spacing() {
    let out = fresh_dir("fold-relief-retro-arc");
    let run = generate_at(RETRO_ARC_SEED, (0, 0), &at_32768(""), &out);
    let transects = retro_arc_fold_maxima(&run);
    assert!(transects.len() >= 20, "only {} transects", transects.len());
    for (cell, maxima) in &transects {
        assert!(
            maxima.len() >= 3,
            "transect at cell {cell}: {} maxima",
            maxima.len()
        );
    }
    let median = median_spacing(&transects, run.continent.metres_per_cell);
    println!(
        "seed {RETRO_ARC_SEED}: {} retro-arc transects, median spacing {median} m",
        transects.len()
    );
    assert!(
        (3500.0..=7500.0).contains(&median),
        "median spacing {median} m"
    );
}

/// `uplift/fold_relief` is zero-mean structure, not a second range height: over
/// each belt (orogen cells of one event, at least 2000 of them) it averages
/// within 0.05 of zero. It is exactly zero on cells without an orogeny and on
/// arc, rift and strike-slip cells, and inside -0.5..=0.5 everywhere. Seed 2
/// carries the large collision belts, `RETRO_ARC_SEED` the retro-arc belts.
#[test]
#[cfg_attr(debug_assertions, ignore = "16k continents run in release (D-17)")]
fn fold_relief_is_zero_mean_on_belts_and_zero_elsewhere() {
    let out = fresh_dir("fold-relief-mean");
    let mut belts = 0;
    for seed in [2, RETRO_ARC_SEED] {
        let run = generate_at(seed, (0, 0), &at_32768(""), &out);
        let orogeny = u8_layer(&run, "tectonics", "orogeny_type");
        let event = u8_layer(&run, "tectonics", "event_id");
        let relief = f32_layer(&run, "uplift", "fold_relief");
        let mut sums = vec![(0.0f64, 0usize); 256];
        for i in 0..relief.len() {
            assert!(
                (-0.5..=0.5).contains(&relief[i]),
                "seed {seed}: cell {i} {}",
                relief[i]
            );
            match orogeny[i] {
                COLLISION | TERRANE | RETRO_ARC => {
                    let s = &mut sums[usize::from(event[i])];
                    s.0 += f64::from(relief[i]);
                    s.1 += 1;
                }
                _ => assert_eq!(relief[i], 0.0, "seed {seed}: cell {i} type {}", orogeny[i]),
            }
        }
        for (id, &(sum, n)) in sums.iter().enumerate() {
            if n < 2000 {
                continue;
            }
            let mean = sum / n as f64;
            println!("seed {seed}: belt of event {id}, {n} cells, mean fold relief {mean}");
            assert!(mean.abs() <= 0.05, "seed {seed}: event {id} mean {mean}");
            belts += 1;
        }
    }
    assert!(belts >= 2, "only {belts} belts checked");
}

/// Changing the fold wavelength moves the fold-relief maxima: widening it from
/// 5000 to 7000 m widens the median spacing of retro-arc ridge maxima.
#[test]
#[cfg_attr(debug_assertions, ignore = "16k continents run in release (D-17)")]
fn fold_wavelength_moves_the_fold_relief_maxima() {
    let out = fresh_dir("fold-relief-wavelength");
    let median = |extra: &str| {
        let run = generate_at(RETRO_ARC_SEED, (0, 0), &at_32768(extra), &out);
        median_spacing(&retro_arc_fold_maxima(&run), run.continent.metres_per_cell)
    };
    let (base, wide) = (median(""), median(r#""uplift":{"fold_wavelength_m":7000}"#));
    println!("median retro-arc ridge spacing {base} -> {wide} m");
    assert!(wide > base, "{wide} <= {base}");
}

/// `uplift/fold_relief` declares itself: a signed f32 ratio in -0.5..=0.5.
#[test]
fn fold_relief_layer_declares_units_and_range() {
    let uplift = PIPELINE
        .iter()
        .find(|s| s.name() == "uplift")
        .expect("uplift stage");
    let spec = uplift
        .outputs()
        .iter()
        .find(|s| s.name == "fold_relief")
        .expect("uplift declares fold_relief");
    assert_eq!(spec.units, "ratio");
    assert_eq!(spec.valid, (-0.5, 0.5));
    assert!(spec.signed);
    assert_eq!(spec.dtype, mapfile::DType::F32);
}

/// Criterion 5 (D-12): changing an uplift structure parameter moves the belts.
/// Widening the fold wavelength from 5000 to 7000 m changes the set of cells
/// with uplift rate at least 200 m/Myr.
#[test]
#[cfg_attr(debug_assertions, ignore = "16k continents run in release (D-17)")]
fn fold_wavelength_moves_the_uplift_belts() {
    let out = fresh_dir("fold-wavelength");
    let fast = |run: &Run| -> Vec<usize> {
        let rate = f32_layer(run, "uplift", "uplift_rate");
        (0..rate.len()).filter(|&i| rate[i] >= 200.0).collect()
    };
    let base = fast(&generate_at(1, (0, 0), &at_32768(""), &out));
    let wide = fast(&generate_at(
        1,
        (0, 0),
        &at_32768(r#""uplift":{"fold_wavelength_m":7000}"#),
        &out,
    ));
    assert!(!base.is_empty(), "seed 1 has uplift belts");
    assert_ne!(base, wide, "fold_wavelength_m moves the belts");
}

/// D-04: arcs draw a volcanic front along the band. Seed 4 has the most active
/// arc of seeds 1-8 at 16k (its only belts are arcs, plan 05). On transects
/// normal to `fold_dir` through active arc cells (orogeny_age 0) across their
/// event's active band (bands cut by the domain border skipped), every rate is
/// positive somewhere and the peak lies within `tectonics.arc_width_m` of the
/// band centre on at least 80 percent of transects. Arc rates are never
/// negative.
#[test]
#[cfg_attr(debug_assertions, ignore = "16k continents run in release (D-17)")]
fn arcs_peak_along_their_volcanic_front() {
    let out = fresh_dir("arcs");
    let run = generate_at(4, (0, 0), &at_32768(""), &out);
    let (w, mpc) = (
        run.continent.width_cells as usize,
        run.continent.metres_per_cell,
    );
    let arc_width = f64::from(TectonicsParams::default().arc_width_m);
    let orogeny = u8_layer(&run, "tectonics", "orogeny_type");
    let event = u8_layer(&run, "tectonics", "event_id");
    let age = f32_layer(&run, "tectonics", "orogeny_age");
    let fold = f32_layer(&run, "tectonics", "fold_dir");
    let rate = f32_layer(&run, "uplift", "uplift_rate");
    let border = |j: usize| {
        let (x, z) = (j % w, j / w);
        x < 2 || z < 2 || x + 2 >= w || z + 2 >= w
    };
    let (mut transects, mut centred) = (0, 0);
    for i in (0..orogeny.len()).step_by(499) {
        if orogeny[i] != ARC {
            continue;
        }
        assert!(rate[i] >= 0.0, "arc cell {i}: {}", rate[i]);
        if age[i] > 0.0 {
            continue;
        }
        let band = |j: usize| orogeny[j] == ARC && event[j] == event[i] && age[j] == 0.0;
        let cells = transect(i, w, f64::from(fold[i]) + 90.0, 1500, band);
        let (first, last) = (cells[0], cells[cells.len() - 1]);
        if cells.len() < 20 || border(first) || border(last) {
            continue;
        }
        let peak = (0..cells.len())
            .max_by(|&a, &b| rate[cells[a]].total_cmp(&rate[cells[b]]))
            .expect("non-empty transect");
        if rate[cells[peak]] <= 0.0 {
            continue;
        }
        let centre = (cells.len() - 1) as f64 / 2.0;
        transects += 1;
        if (peak as f64 - centre).abs() * mpc <= arc_width {
            centred += 1;
        }
    }
    println!("seed 4: arc peak near the band centre on {centred} of {transects} transects");
    assert!(transects >= 50, "only {transects} arc transects");
    assert!(
        centred * 5 >= transects * 4,
        "{centred} of {transects} transects centred"
    );
}

/// D-04: rifts subside in half-grabens and rise on their shoulders. Seed 3 has
/// the most rift cells of seeds 1-8 at 16k (90237, after the 01.2-14 final
/// Wilson closure). (The alternation of the graben
/// side between segments is `structure::half_graben`'s unit test.)
#[test]
#[cfg_attr(debug_assertions, ignore = "16k continents run in release (D-17)")]
fn rifts_have_grabens_and_shoulders() {
    let out = fresh_dir("rifts");
    let run = generate_at(3, (0, 0), &at_32768(""), &out);
    let orogeny = u8_layer(&run, "tectonics", "orogeny_type");
    let rate = f32_layer(&run, "uplift", "uplift_rate");
    let rift = |pred: fn(f32) -> bool| {
        (0..rate.len())
            .filter(|&i| orogeny[i] == RIFT && pred(rate[i]))
            .count()
    };
    let (graben, shoulder) = (rift(|r| r < 0.0), rift(|r| r > 0.0));
    println!("seed 3: {graben} graben cells, {shoulder} shoulder cells");
    assert!(graben > 1000 && shoulder > 1000, "{graben} / {shoulder}");
}

/// D-04: strike-slip zones push up at restraining bends and pull apart at
/// releasing ones. Seed 1 (transforms on every seed) has both, and the bends
/// follow the history's kinematics: on active transform boundary cells, the
/// mean closing rate under push-ups (rate above 50 m/Myr) exceeds the mean
/// under pull-aparts (below -50 m/Myr).
#[test]
#[cfg_attr(debug_assertions, ignore = "16k continents run in release (D-17)")]
fn strike_slip_bends_push_up_and_pull_apart() {
    let out = fresh_dir("bends");
    let run = generate_at(1, (0, 0), &at_32768(""), &out);
    let orogeny = u8_layer(&run, "tectonics", "orogeny_type");
    let boundary = u8_layer(&run, "tectonics", "boundary_type");
    let closing = f32_layer(&run, "tectonics", "closing_rate");
    let rate = f32_layer(&run, "uplift", "uplift_rate");
    let fault = |i: usize| orogeny[i] == STRIKE_SLIP;
    let up = (0..rate.len())
        .filter(|&i| fault(i) && rate[i] > 0.0)
        .count();
    let down = (0..rate.len())
        .filter(|&i| fault(i) && rate[i] < 0.0)
        .count();
    assert!(
        up > 0 && down > 0,
        "{up} push-up and {down} pull-apart cells"
    );
    let mean_closing = |pred: &dyn Fn(f32) -> bool| {
        let v: Vec<f64> = (0..rate.len())
            .filter(|&i| fault(i) && boundary[i] == TRANSFORM && pred(rate[i]))
            .map(|i| f64::from(closing[i]))
            .collect();
        v.iter().sum::<f64>() / v.len().max(1) as f64
    };
    let (push, pull) = (mean_closing(&|r| r > 50.0), mean_closing(&|r| r < -50.0));
    println!("seed 1: mean closing {push} mm/yr under push-ups, {pull} under pull-aparts");
    assert!(push > pull, "{push} <= {pull}");
}

/// D-12 criterion 5: young orogens uplift faster than old ones. Seed 2 has
/// both active (orogeny_age under 20 Myr) and old (over 100 Myr) collision
/// belts at 16k.
#[test]
#[cfg_attr(debug_assertions, ignore = "16k continents run in release (D-17)")]
fn young_collisions_uplift_faster_than_old_ones() {
    let out = fresh_dir("young-old");
    let run = generate_at(2, (0, 0), &at_32768(""), &out);
    let orogeny = u8_layer(&run, "tectonics", "orogeny_type");
    let age = f32_layer(&run, "tectonics", "orogeny_age");
    let rate = f32_layer(&run, "uplift", "uplift_rate");
    let mean = |pred: &dyn Fn(f32) -> bool| {
        let v: Vec<f64> = (0..rate.len())
            .filter(|&i| orogeny[i] == COLLISION && pred(age[i]))
            .map(|i| f64::from(rate[i]))
            .collect();
        assert!(!v.is_empty(), "seed 2 has the age class");
        v.iter().sum::<f64>() / v.len() as f64
    };
    let (young, old) = (mean(&|a| a < 20.0), mean(&|a| a > 100.0));
    println!("seed 2: mean collision uplift young {young}, old {old} m/Myr");
    assert!(young > old, "{young} <= {old}");
}

/// D-09/D-12: belts trace to logged events. Every cell uplifting at 200 m/Myr
/// or more carries a non-zero `tectonics/event_id`.
#[test]
#[cfg_attr(debug_assertions, ignore = "16k continents run in release (D-17)")]
fn fast_uplift_traces_to_an_event() {
    let out = fresh_dir("traced");
    for seed in [1, 2, 3] {
        let run = generate_at(seed, (0, 0), &at_32768(""), &out);
        let event = u8_layer(&run, "tectonics", "event_id");
        let rate = f32_layer(&run, "uplift", "uplift_rate");
        let fast = (0..rate.len()).filter(|&i| rate[i] >= 200.0).count();
        assert!(fast > 0, "seed {seed} has fast uplift");
        for i in 0..rate.len() {
            if rate[i] >= 200.0 {
                assert_ne!(event[i], 0, "seed {seed}: cell {i} at {} m/Myr", rate[i]);
            }
        }
    }
}

/// D-10/D-11: erodibility marks hard cores and soft fills. On seeds 1, 3 and 4
/// (seeds of 1-12 with collisions and rifts at 16k after the 2026-11-20
/// tectonic compression; none of 1-12 has a below-sea foreland basin at the
/// compressed widths, so that part only runs where one appears):
/// cratons (continental, no
/// orogeny, crust older than 1000 Myr) average below 1, rift cells and
/// foreland-basin cells (crust low_cause 2, where present) above 1.
/// Erodibility stays in 0.1..=10 and fabric in 0..=1, 0 off orogens.
#[test]
#[cfg_attr(debug_assertions, ignore = "16k continents run in release (D-17)")]
fn erodibility_is_hard_in_cratons_and_soft_in_fills() {
    let out = fresh_dir("erodibility");
    for seed in [1, 3, 4] {
        let run = generate_at(seed, (0, 0), &at_32768(""), &out);
        let crust_type = u8_layer(&run, "tectonics", "crust_type");
        let crust_age = f32_layer(&run, "tectonics", "crust_age");
        let orogeny = u8_layer(&run, "tectonics", "orogeny_type");
        let low_cause = u8_layer(&run, "crust", "low_cause");
        let k = f32_layer(&run, "uplift", "erodibility");
        let fabric = f32_layer(&run, "uplift", "fabric");
        let mean = |pred: &dyn Fn(usize) -> bool| {
            let v: Vec<f64> = (0..k.len())
                .filter(|&i| pred(i))
                .map(|i| f64::from(k[i]))
                .collect();
            (v.iter().sum::<f64>() / v.len().max(1) as f64, v.len())
        };
        let craton = mean(&|i| crust_type[i] == 2 && orogeny[i] == 0 && crust_age[i] > 1000.0);
        let rift = mean(&|i| orogeny[i] == RIFT);
        let foreland = mean(&|i| low_cause[i] == 2);
        println!(
            "seed {seed}: erodibility craton {craton:?}, rift {rift:?}, foreland {foreland:?}"
        );
        assert!(
            craton.1 > 0 && craton.0 < 1.0,
            "seed {seed}: craton {craton:?}"
        );
        assert!(rift.1 > 0 && rift.0 > 1.0, "seed {seed}: rift {rift:?}");
        assert!(
            foreland.1 == 0 || foreland.0 > 1.0,
            "seed {seed}: foreland {foreland:?}"
        );
        for i in 0..k.len() {
            assert!(
                (0.1..=10.0).contains(&k[i]),
                "seed {seed}: cell {i} k {}",
                k[i]
            );
            assert!((0.0..=1.0).contains(&fabric[i]), "seed {seed}: cell {i}");
            if orogeny[i] == 0 {
                assert_eq!(fabric[i], 0.0, "seed {seed}: cell {i}");
            }
        }
    }
}

/// D-10: hard and soft bands follow an old orogen's grain. Seed 11 is the lowest
/// seed with old collision belts (orogeny_age over 100 Myr) at 16k after the
/// 01.2-14 final Wilson closure (240067 cells; the young final collision
/// overprints the old belts of seeds 1-10, at most 10020 cells). Along transects normal
/// to `fold_dir` across at least 20 km of old collision cells, erodibility
/// minus its transect mean changes sign at least 3 times.
#[test]
#[cfg_attr(debug_assertions, ignore = "16k continents run in release (D-17)")]
fn old_orogens_band_erodibility_along_the_grain() {
    let out = fresh_dir("bands");
    let run = generate_at(11, (0, 0), &at_32768(""), &out);
    let (w, mpc) = (
        run.continent.width_cells as usize,
        run.continent.metres_per_cell,
    );
    let orogeny = u8_layer(&run, "tectonics", "orogeny_type");
    let age = f32_layer(&run, "tectonics", "orogeny_age");
    let fold = f32_layer(&run, "tectonics", "fold_dir");
    let k = f32_layer(&run, "uplift", "erodibility");
    let old = |j: usize| orogeny[j] == COLLISION && age[j] > 100.0;
    let min_cells = (20_000.0 / mpc) as usize;
    let mut transects = 0;
    for i in (0..k.len()).step_by(499) {
        if !old(i) {
            continue;
        }
        let cells = transect(i, w, f64::from(fold[i]) + 90.0, 100, old);
        if cells.len() < min_cells {
            continue;
        }
        let mean = cells.iter().map(|&j| f64::from(k[j])).sum::<f64>() / cells.len() as f64;
        let above: Vec<bool> = cells.iter().map(|&j| f64::from(k[j]) > mean).collect();
        let changes = above.windows(2).filter(|p| p[0] != p[1]).count();
        assert!(changes >= 3, "transect at cell {i}: {changes} sign changes");
        transects += 1;
    }
    println!("seed 11: {transects} old-orogen transects banded");
    assert!(transects >= 20, "only {transects} transects");
}

/// D-04: structure stays on the history's settings. Cells without an orogeny
/// farther than 50 km from any active boundary do not uplift.
#[test]
#[cfg_attr(debug_assertions, ignore = "16k continents run in release (D-17)")]
fn no_uplift_far_from_orogens_and_boundaries() {
    let out = fresh_dir("quiet-interiors");
    for seed in [1, 2, 3] {
        let run = generate_at(seed, (0, 0), &at_32768(""), &out);
        let orogeny = u8_layer(&run, "tectonics", "orogeny_type");
        let edge = f32_layer(&run, "tectonics", "plate_edge_dist");
        let rate = f32_layer(&run, "uplift", "uplift_rate");
        for i in 0..rate.len() {
            if orogeny[i] == 0 && edge[i] > 50_000.0 {
                assert_eq!(rate[i], 0.0, "seed {seed}: cell {i}");
            }
        }
    }
}

/// Criterion 5 / D-12: with zero noise every height is exactly the crust
/// elevation.
#[test]
fn zero_noise_height_is_crust_elevation_bit_for_bit() {
    let out = fresh_dir("zero-noise");
    let zero = at_8192(r#""relief":{"noise_amplitude_m":0}"#);
    for seed in [1, 2, 3] {
        let run = generate_at(seed, (0, 0), &zero, &out);
        let elevation = f32_layer(&run, "crust", "elevation");
        let height = f32_layer(&run, "relief", "height");
        for (i, (h, e)) in height.iter().zip(&elevation).enumerate() {
            assert_eq!(h.to_bits(), e.to_bits(), "seed {seed}: cell {i}");
        }
    }
}

/// Criterion 5 / D-12: the high ground stands on thickened crust. Every cell at
/// or above 1500 m lies on crust at least 5 km thicker than normal continental
/// crust.
#[test]
#[cfg_attr(debug_assertions, ignore = "16k continents run in release (D-17)")]
fn high_ground_stands_on_thickened_crust() {
    let out = fresh_dir("thickened");
    let thick = f64::from(TectonicsParams::default().continental_thickness_m) + 5000.0;
    for seed in [1, 2, 3] {
        let run = generate_at(seed, (0, 0), &at_32768(""), &out);
        let height = f32_layer(&run, "relief", "height");
        let thickness = f32_layer(&run, "tectonics", "thickness");
        let top = max(&height);
        println!("seed {seed}: max height {top} m");
        assert!(top > 1000.0, "seed {seed}: max height {top} m");
        for (i, (&h, &t)) in height.iter().zip(&thickness).enumerate() {
            if h >= 1500.0 {
                assert!(
                    f64::from(t) >= thick,
                    "seed {seed}: cell {i} at {h} m on {t} m crust"
                );
            }
        }
    }
}

/// Cells at or above 1000 m.
fn high_cells(run: &Run) -> Vec<usize> {
    let height = f32_layer(run, "relief", "height");
    (0..height.len()).filter(|&i| height[i] >= 1000.0).collect()
}

/// Criterion 5 / D-12: changing a tectonics parameter moves the ranges, and
/// changing an uplift parameter moves the uplift belts.
#[test]
#[cfg_attr(debug_assertions, ignore = "16k continents run in release (D-17)")]
fn ranges_move_with_tectonics_and_uplift_parameters() {
    let out = fresh_dir("moving-ranges");
    let baseline = generate_at(1, (0, 0), &at_32768(""), &out);
    let s0 = high_cells(&baseline);
    assert!(!s0.is_empty(), "baseline has high ground");

    let slow = generate_at(
        1,
        (0, 0),
        &at_32768(r#""tectonics":{"speed_max_mm_yr":40}"#),
        &out,
    );
    assert_ne!(high_cells(&slow), s0, "speed_max_mm_yr moves the ranges");

    let base_max = max(&f32_layer(&baseline, "uplift", "uplift_rate"));
    let half = generate_at(
        1,
        (0, 0),
        &at_32768(r#""uplift":{"orogen_rate_m_per_myr":1500}"#),
        &out,
    );
    let half_max = max(&f32_layer(&half, "uplift", "uplift_rate"));
    println!("max uplift rate {base_max} -> {half_max} m/Myr");
    assert!(base_max > 0.0, "baseline has an uplifting orogen");
    assert!(half_max < base_max, "{half_max} < {base_max}");
}

/// Criterion 5 / D-12 through `report::report` (the definition `tethys report`
/// uses) on the cases the 01.2 survey and verifier saw fail: a flat (4), an
/// arc-and-terrane (9) and an arc-only (15) continent at default size, and two
/// collision seeds (1, 2) and a flat seed (8) at 8192 blocks. Every case runs and
/// every failure is listed, so one failing case does not hide the others.
#[test]
#[cfg_attr(
    debug_assertions,
    ignore = "six report runs (four generates each) run in release (D-17)"
)]
fn criterion5_holds_across_seeds_and_sizes() {
    let cases = [
        (4, "default", Overrides::default()),
        (9, "default", Overrides::default()),
        (15, "default", Overrides::default()),
        (1, "8192", at_8192("")),
        (2, "8192", at_8192("")),
        (8, "8192", at_8192("")),
    ];
    let mut failures = Vec::new();
    for (seed, label, overrides) in &cases {
        let dir = fresh_dir(&format!("criterion5-{seed}-{label}"));
        let rep = report::report(*seed, &[(0, 0)], overrides, &dir, None).expect("report runs");
        let check = rep.continents[0]
            .checks
            .iter()
            .find(|c| c.name == "criterion5")
            .expect("the report has a criterion5 check");
        let verdict = if check.passed { "PASS" } else { "FAIL" };
        println!("seed {seed} {label}: {verdict} {}", check.detail);
        if !check.passed {
            failures.push(format!("seed {seed} {label}: {}", check.detail));
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
    assert!(
        failures.is_empty(),
        "criterion 5 failed on {} case(s):\n{}",
        failures.len(),
        failures.join("\n")
    );
}

/// ENG-07 / Pitfall 7: default noise adds bounded detail, never moves a cell
/// across sea level and touches most cells.
#[test]
fn noise_perturbs_detail_but_never_crosses_sea_level() {
    let out = fresh_dir("detail-only");
    let amplitude = ReliefParams::default().noise_amplitude_m;
    for seed in [1, 2, 3] {
        let run = generate_at(seed, (0, 0), &at_8192(""), &out);
        let sea = run.continent.sea_level_m;
        let elevation = f32_layer(&run, "crust", "elevation");
        let height = f32_layer(&run, "relief", "height");
        let mut perturbed = 0usize;
        for (i, (&h, &e)) in height.iter().zip(&elevation).enumerate() {
            let detail = h - e;
            assert!(
                detail.abs() <= amplitude + 0.01,
                "seed {seed}: cell {i} detail {detail} m"
            );
            assert_eq!(h >= sea, e >= sea, "seed {seed}: cell {i} {e} -> {h} m");
            if detail != 0.0 {
                perturbed += 1;
            }
        }
        assert!(
            perturbed > height.len() / 2,
            "seed {seed}: noise touched only {perturbed} cells"
        );
    }
}

/// ENG-02: a relief-only change reuses the tectonics, crust and uplift files and
/// writes a second relief file beside the first.
#[test]
fn relief_only_change_restarts_from_relief() {
    let out = fresh_dir("restart");
    let first = generate_at(1, (0, 0), &at_8192(""), &out);
    let second = generate_at(
        1,
        (0, 0),
        &at_8192(r#""relief":{"noise_amplitude_m":50}"#),
        &out,
    );
    for name in ["tectonics", "crust", "uplift"] {
        let (a, b) = (stage(&first, name), stage(&second, name));
        assert!(b.cached, "{name} is reused");
        assert_eq!(a.path, b.path, "{name} path");
        assert_eq!(a.file_hash, b.file_hash, "{name} blake3");
    }
    let (a, b) = (stage(&first, "relief"), stage(&second, "relief"));
    assert!(!b.cached, "relief recomputes");
    assert_ne!(a.cache_key, b.cache_key);
    assert_ne!(a.path, b.path);
    assert!(a.path.exists() && b.path.exists());
}

/// D-15 / ENG-06: the ocean ring holds on the final height layer for the 3x3
/// grid at default sizes: every cell within a quarter of the edge fade band is
/// deeper than 4500 m.
#[test]
fn ocean_ring_holds_on_final_height() {
    let out = fresh_dir("ring");
    for kx in -1..=1 {
        for kz in -1..=1 {
            let run = generate_at(42, (kx, kz), &Overrides::default(), &out);
            let sea = run.continent.sea_level_m;
            let mpc = run.continent.metres_per_cell;
            let height = f32_layer(&run, "relief", "height");
            let (w, h) = (
                run.continent.width_cells as usize,
                run.continent.height_cells as usize,
            );
            // The fade band of this continent (narrower on a small domain).
            let ring_m = edge_fade_m_for(w as f64 * mpc, &CrustParams::default()) / 4.0;
            for z in 0..h {
                for x in 0..w {
                    let edge = x.min(w - 1 - x).min(z).min(h - 1 - z);
                    let v = height[z * w + x];
                    if (edge as f64 + 0.5) * mpc < ring_m {
                        assert!(
                            v < sea - 4500.0,
                            "k=({kx},{kz}) cell ({x},{z}) in the ring has {v} m"
                        );
                    }
                }
            }
        }
    }
}

/// ENG-03 / D-10: every height-like layer is in metres.
#[test]
fn metre_layers_declare_units_m() {
    let mut seen = Vec::new();
    for stage in PIPELINE {
        for spec in stage.outputs() {
            if ["elevation", "height", "thickness"].contains(&spec.name) {
                assert_eq!(spec.units, "m", "{}/{}", stage.name(), spec.name);
                seen.push(spec.name);
            }
        }
    }
    seen.sort_unstable();
    assert_eq!(seen, ["elevation", "height", "thickness"]);
}
