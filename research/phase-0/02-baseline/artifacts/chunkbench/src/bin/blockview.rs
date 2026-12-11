//! Phase-0 baseline block-scale view (measurement only): the surface the game would build,
//! one pixel per block column, from `OpenWorld::fill_chunk` (the call behind the JNI native).
//!
//! usage: blockview <cache-root> <seed> <x0> <z0> <size-blocks> <out.ppm> [SECTION.FIELD=VALUE ...] [preset=NAME]
//!
//! (x0, z0) is the north-west corner in playable blocks, snapped down to a chunk; size is
//! snapped up to whole chunks. Writes a binary PPM: land green -> tan -> grey -> white by
//! height above the sea (0, 100, 300, 600, 1,000 blocks), water blue by depth, hillshaded from
//! the north-west in block units (so slopes read as the player meets them: 1 block up per
//! block across is 45 degrees). Prints one JSON line of block statistics for the window.

use std::io::Write;
use std::path::Path;

use tethys_engine::column::ColumnSettings;
use tethys_engine::params::Overrides;
use tethys_engine::world::session::OpenWorld;

fn ramp(stops: &[(f64, [f64; 3])], v: f64) -> [f64; 3] {
    let k = stops.iter().rposition(|s| s.0 <= v).unwrap_or(0);
    if k + 1 == stops.len() {
        return stops[k].1;
    }
    let (a, b) = (stops[k], stops[k + 1]);
    let f = ((v - a.0) / (b.0 - a.0)).clamp(0.0, 1.0);
    [0, 1, 2].map(|c| a.1[c] + f * (b.1[c] - a.1[c]))
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 7 {
        eprintln!("usage: blockview <cache-root> <seed> <x0> <z0> <size-blocks> <out.ppm> [SECTION.FIELD=VALUE ...] [preset=NAME]");
        std::process::exit(2);
    }
    let cache = Path::new(&args[1]);
    let seed: u64 = args[2].parse().expect("seed");
    let x0: i64 = args[3].parse::<i64>().expect("x0") & !15;
    let z0: i64 = args[4].parse::<i64>().expect("z0") & !15;
    let chunks = (args[5].parse::<i64>().expect("size") + 15) / 16;
    let n = (chunks * 16) as usize;
    let mut overrides = Overrides::default();
    let mut preset = None;
    for item in &args[7..] {
        let (k, v) = item.split_once('=').expect("SECTION.FIELD=VALUE");
        if k == "preset" {
            preset = Some(v.to_owned());
        } else {
            overrides.set(k, v).expect("override");
        }
    }
    if let Some(name) = &preset {
        overrides.apply_preset(name).expect("preset");
    }
    let settings = ColumnSettings::default();
    let world = OpenWorld::open(cache, seed, &overrides, settings, &|_| {}, &|why| {
        eprintln!("log: {why}");
    })
    .expect("open");
    let mut surface = vec![0i32; n * n];
    let mut water = vec![0i32; n * n];
    for cz in 0..chunks {
        for cx in 0..chunks {
            let cols = world
                .fill_chunk((x0 / 16 + cx) as i32, (z0 / 16 + cz) as i32)
                .expect("fill_chunk");
            for (i, c) in cols.iter().enumerate() {
                let (x, z) = ((cx * 16) as usize + i % 16, (cz * 16) as usize + i / 16);
                surface[z * n + x] = c.surface_y;
                water[z * n + x] = c.water_y;
            }
        }
    }
    world.cancel_builder();

    const LAND: [(f64, [f64; 3]); 6] = [
        (0.0, [86.0, 140.0, 78.0]),
        (100.0, [150.0, 172.0, 96.0]),
        (300.0, [186.0, 160.0, 108.0]),
        (600.0, [150.0, 128.0, 112.0]),
        (1000.0, [200.0, 200.0, 205.0]),
        (1500.0, [252.0, 252.0, 252.0]),
    ];
    const SEA: [(f64, [f64; 3]); 3] = [
        (0.0, [140.0, 200.0, 220.0]),
        (40.0, [70.0, 140.0, 200.0]),
        (400.0, [20.0, 50.0, 120.0]),
    ];
    let at = |x: i64, z: i64| -> f64 {
        let (x, z) = (x.clamp(0, n as i64 - 1) as usize, z.clamp(0, n as i64 - 1) as usize);
        f64::from(surface[z * n + x])
    };
    // Light from the north-west, 45 degrees up.
    let l = {
        let (az, alt) = (315.0_f64.to_radians(), 45.0_f64.to_radians());
        [az.sin() * alt.cos(), -az.cos() * alt.cos(), alt.sin()]
    };
    let mut rgb = Vec::with_capacity(n * n * 3);
    for z in 0..n as i64 {
        for x in 0..n as i64 {
            let i = z as usize * n + x as usize;
            let wet = water[i] > surface[i];
            let dzdx = (at(x + 1, z) - at(x - 1, z)) / 2.0;
            let dzdz = (at(x, z + 1) - at(x, z - 1)) / 2.0;
            let norm = (dzdx * dzdx + dzdz * dzdz + 1.0).sqrt();
            // normal = (-dzdx, -dzdz, 1) / norm; image z grows southwards.
            let shade = ((-dzdx * l[0] - dzdz * l[1] + l[2]) / norm).clamp(0.0, 1.0);
            let (colour, light) = if wet {
                (ramp(&SEA, f64::from(water[i] - surface[i])), 0.75 + 0.25 * shade / l[2])
            } else {
                (
                    ramp(&LAND, f64::from(surface[i] - settings.sea_level_y)),
                    0.35 + 0.65 * shade / l[2],
                )
            };
            for c in colour {
                rgb.push((c * light).round().clamp(0.0, 255.0) as u8);
            }
        }
    }
    let mut f = std::io::BufWriter::new(std::fs::File::create(&args[6]).expect("create"));
    write!(f, "P6\n{n} {n}\n255\n").expect("write");
    f.write_all(&rgb).expect("write");

    // Block statistics of the window (dry columns only for the step shares).
    let dry = |i: usize| water[i] == surface[i];
    let land = (0..n * n).filter(|&i| dry(i)).count();
    let mut steps = [0u64; 5];
    let mut pairs = 0u64;
    for z in 0..n {
        for x in 0..n {
            let i = z * n + x;
            if !dry(i) {
                continue;
            }
            for j in [if x + 1 < n { Some(i + 1) } else { None }, if z + 1 < n { Some(i + n) } else { None }]
                .into_iter()
                .flatten()
            {
                if dry(j) {
                    let d = (surface[i] - surface[j]).unsigned_abs().min(4) as usize;
                    steps[d] += 1;
                    pairs += 1;
                }
            }
        }
    }
    let (lo, hi) = surface.iter().fold((i32::MAX, i32::MIN), |(a, b), &v| (a.min(v), b.max(v)));
    let share = |k: usize| 100.0 * steps[k] as f64 / pairs.max(1) as f64;
    println!(
        "{{\"seed\": {seed}, \"x0\": {x0}, \"z0\": {z0}, \"size\": {n}, \"land_pct\": {:.1}, \"surface_y_min\": {lo}, \"surface_y_max\": {hi}, \"neighbour_step_pct\": {{\"0\": {:.2}, \"1\": {:.2}, \"2\": {:.2}, \"3\": {:.2}, \"4+\": {:.3}}}}}",
        100.0 * land as f64 / (n * n) as f64,
        share(0), share(1), share(2), share(3), share(4)
    );
}
