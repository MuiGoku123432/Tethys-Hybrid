//! Phase-0 baseline terrain statistics of one height layer of a `.tmap` map file
//! (measurement only; reads through `tethys_engine::mapfile`).
//!
//! usage: tmapstats <file.tmap> <layer>
//!
//! Prints one JSON object. Definitions (all on the file's own grid, cell = metres_per_cell):
//! - land: height > 0 m.
//! - hypsometry: percentiles of land height; shares of land below / above fixed heights.
//! - slope: central-difference gradient magnitude on land cells with four land neighbours.
//! - relief_10km: max - min of height in non-overlapping 25 x 25 cell windows that are all land.
//! - gradient_axis_share: of land cells steeper than 2 %, the share whose downslope direction is
//!   within 5 degrees of a grid axis (N, E, S or W). An isotropic surface gives 11.1 %.
//! - coast_straight: the coast is the set of unit edges between a land cell and a sea cell;
//!   share of those edges lying in an unbroken collinear axis-aligned run of >= 20 edges
//!   (8 km at 400 m), and the longest such run.
//! - flat_share: land cells with slope below 0.5 % (2 m per 400 m cell).

use tethys_engine::mapfile::{self, LayerData};

fn pct(sorted: &[f32], p: f64) -> f32 {
    if sorted.is_empty() {
        return f32::NAN;
    }
    sorted[((sorted.len() - 1) as f64 * p).round() as usize]
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() != 3 {
        eprintln!("usage: tmapstats <file.tmap> <layer>");
        std::process::exit(2);
    }
    let file = mapfile::read(std::path::Path::new(&args[1])).expect("read");
    let (w, h) = (file.header.width as usize, file.header.height as usize);
    let cell = file.header.metres_per_cell;
    let layer = file.layers.iter().find(|l| l.name == args[2]).expect("layer");
    let LayerData::F32(v) = &layer.data else { panic!("layer is not f32") };
    let land = |i: usize| v[i] > 0.0;
    let n_land = (0..w * h).filter(|&i| land(i)).count();
    let mut heights: Vec<f32> = (0..w * h).filter(|&i| land(i)).map(|i| v[i]).collect();
    heights.sort_by(f32::total_cmp);
    let below = |m: f32| 100.0 * heights.partition_point(|&x| x < m) as f64 / heights.len().max(1) as f64;

    let mut slopes: Vec<f32> = Vec::new();
    let (mut steep, mut axis) = (0u64, 0u64);
    for z in 1..h - 1 {
        for x in 1..w - 1 {
            let i = z * w + x;
            if !(land(i) && land(i - 1) && land(i + 1) && land(i - w) && land(i + w)) {
                continue;
            }
            let gx = f64::from(v[i + 1] - v[i - 1]) / (2.0 * cell);
            let gz = f64::from(v[i + w] - v[i - w]) / (2.0 * cell);
            let s = (gx * gx + gz * gz).sqrt();
            slopes.push(s as f32);
            if s > 0.02 {
                steep += 1;
                let a = gz.atan2(gx).to_degrees().rem_euclid(90.0);
                if a < 5.0 || a > 85.0 {
                    axis += 1;
                }
            }
        }
    }
    slopes.sort_by(f32::total_cmp);
    let flat = 100.0 * slopes.partition_point(|&s| s < 0.005) as f64 / slopes.len().max(1) as f64;

    let mut relief: Vec<f32> = Vec::new();
    const WIN: usize = 25;
    for wz in 0..h / WIN {
        for wx in 0..w / WIN {
            let (mut lo, mut hi, mut all) = (f32::MAX, f32::MIN, true);
            for z in wz * WIN..(wz + 1) * WIN {
                for x in wx * WIN..(wx + 1) * WIN {
                    let i = z * w + x;
                    all &= land(i);
                    lo = lo.min(v[i]);
                    hi = hi.max(v[i]);
                }
            }
            if all {
                relief.push(hi - lo);
            }
        }
    }
    relief.sort_by(f32::total_cmp);

    // Coast edges: vertical edges between (x, z) and (x + 1, z), horizontal between (x, z) and
    // (x, z + 1). A vertical edge continues along z; a horizontal one along x.
    let (mut edges, mut in_runs, mut longest) = (0u64, 0u64, 0u64);
    for x in 0..w - 1 {
        let mut run = 0u64;
        for z in 0..=h {
            let on = z < h && land(z * w + x) != land(z * w + x + 1);
            if on {
                run += 1;
            } else {
                edges += run;
                if run >= 20 {
                    in_runs += run;
                }
                longest = longest.max(run);
                run = 0;
            }
        }
    }
    for z in 0..h - 1 {
        let mut run = 0u64;
        for x in 0..=w {
            let on = x < w && land(z * w + x) != land((z + 1) * w + x);
            if on {
                run += 1;
            } else {
                edges += run;
                if run >= 20 {
                    in_runs += run;
                }
                longest = longest.max(run);
                run = 0;
            }
        }
    }
    println!(
        "{{\"file\": \"{}\", \"layer\": \"{}\", \"seed\": {}, \"cells\": [{w}, {h}], \"metres_per_cell\": {cell}, \
\"extent_km\": {:.1}, \"land_pct\": {:.2}, \"land_km2\": {:.0}, \
\"land_height_m\": {{\"p10\": {:.0}, \"p50\": {:.0}, \"p90\": {:.0}, \"p99\": {:.0}, \"max\": {:.0}}}, \
\"land_below_pct\": {{\"100\": {:.1}, \"500\": {:.1}, \"1000\": {:.1}, \"2000\": {:.1}, \"3000\": {:.1}}}, \
\"slope_m_per_m\": {{\"p50\": {:.4}, \"p90\": {:.4}, \"p99\": {:.4}}}, \"flat_share_pct\": {:.1}, \
\"relief_10km_m\": {{\"windows\": {}, \"p10\": {:.0}, \"p50\": {:.0}, \"p90\": {:.0}, \"max\": {:.0}}}, \
\"gradient_axis_share_pct\": {:.1}, \"steep_cells\": {steep}, \
\"coast_straight\": {{\"edges\": {edges}, \"share_in_runs_ge_8km_pct\": {:.1}, \"longest_run_km\": {:.1}}}}}",
        std::path::Path::new(&args[1]).file_name().unwrap().to_string_lossy(),
        args[2],
        file.header.seed,
        w as f64 * cell / 1000.0,
        100.0 * n_land as f64 / (w * h) as f64,
        n_land as f64 * cell * cell / 1e6,
        pct(&heights, 0.1), pct(&heights, 0.5), pct(&heights, 0.9), pct(&heights, 0.99),
        heights.last().copied().unwrap_or(f32::NAN),
        below(100.0), below(500.0), below(1000.0), below(2000.0), below(3000.0),
        pct(&slopes, 0.5), pct(&slopes, 0.9), pct(&slopes, 0.99), flat,
        relief.len(), pct(&relief, 0.1), pct(&relief, 0.5), pct(&relief, 0.9),
        relief.last().copied().unwrap_or(f32::NAN),
        100.0 * axis as f64 / steep.max(1) as f64,
        100.0 * in_runs as f64 / edges.max(1) as f64,
        longest as f64 * cell / 1000.0
    );
}
