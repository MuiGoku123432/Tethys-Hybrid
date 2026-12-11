//! Phase-0 baseline chunk sampling benchmark (measurement only).
//!
//! usage: chunkbench <cache-root> <seed> <mode: warm|cold> [SECTION.FIELD=VALUE ...] [preset=NAME]
//!
//! Opens the finite world of <seed> stored under <cache-root> through
//! `tethys_engine::world::session::OpenWorld` (the object the JNI native wraps: one
//! `fill_chunk` call per Minecraft chunk) and times the calls. Prints one JSON object.
//!
//! warm: the cache holds every land region already (after `tethys world regions`).
//! cold: the cache holds the world and broad files but no region files, so the first
//!       exact chunk of a region waits for that region's build.

use std::path::Path;
use std::time::Instant;

use tethys_engine::column::ColumnSettings;
use tethys_engine::params::Overrides;
use tethys_engine::world::session::OpenWorld;

fn pct(sorted: &[f64], p: f64) -> f64 {
    if sorted.is_empty() {
        return f64::NAN;
    }
    let i = ((sorted.len() - 1) as f64 * p).round() as usize;
    sorted[i]
}

fn summary(name: &str, mut v: Vec<f64>, unit: &str) -> String {
    v.sort_by(f64::total_cmp);
    let mean = v.iter().sum::<f64>() / v.len().max(1) as f64;
    format!(
        "\"{name}\": {{\"unit\": \"{unit}\", \"n\": {}, \"min\": {:.3}, \"p50\": {:.3}, \"p95\": {:.3}, \"p99\": {:.3}, \"max\": {:.3}, \"mean\": {:.3}}}",
        v.len(),
        v.first().copied().unwrap_or(f64::NAN),
        pct(&v, 0.5),
        pct(&v, 0.95),
        pct(&v, 0.99),
        v.last().copied().unwrap_or(f64::NAN),
        mean
    )
}

/// splitmix64, for a fixed pseudo-random chunk order.
fn mix(state: &mut u64) -> u64 {
    *state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut z = *state;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 4 {
        eprintln!("usage: chunkbench <cache-root> <seed> <warm|cold> [SECTION.FIELD=VALUE ...] [preset=NAME]");
        std::process::exit(2);
    }
    let cache = Path::new(&args[1]);
    let seed: u64 = args[2].parse().expect("seed");
    let mode = args[3].as_str();
    let mut overrides = Overrides::default();
    let mut preset = None;
    for item in &args[4..] {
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
    let reopened = std::sync::atomic::AtomicBool::new(true);
    let t = Instant::now();
    let world = OpenWorld::open(cache, seed, &overrides, settings, &|_| {}, &|why| {
        reopened.store(false, std::sync::atomic::Ordering::Relaxed);
        eprintln!("log: {why}");
    })
    .expect("open");
    let open_s = t.elapsed().as_secs_f64();
    let mut out: Vec<String> = Vec::new();
    out.push(format!("\"seed\": {seed}, \"mode\": \"{mode}\", \"open_s\": {open_s:.3}"));
    out.push(format!(
        "\"stored_world_used\": {}",
        reopened.load(std::sync::atomic::Ordering::Relaxed)
    ));

    // Land probes: region centres (12,288-block lattice) whose column is dry, from the
    // no-wait column (broad pass where a region is not built).
    const REGION: i64 = 12_288;
    let mut land: Vec<(i64, i64)> = Vec::new();
    let mut side = 0;
    for rz in 0..64 {
        let z = rz * REGION + REGION / 2;
        for rx in 0..64 {
            let x = rx * REGION + REGION / 2;
            let c = world.column_now(x, z).expect("column_now");
            if c.surface_y == c.water_y && c.surface_y >= settings.sea_level_y {
                land.push((x, z));
            }
            side = side.max(rx + 1);
        }
    }
    let _ = side;
    out.push(format!("\"land_region_centres\": {}", land.len()));
    let spawn = world.spawn().expect("spawn");
    out.push(format!("\"spawn\": [{}, {}, {}]", spawn.x, spawn.y, spawn.z));

    if mode == "cold" {
        // First exact chunk in regions that are not built: spawn first, then land region
        // centres far from the world centre (the builder works outwards from the centre).
        let mut targets = vec![(spawn.x, spawn.z)];
        let mut far = land.clone();
        far.sort_by_key(|&(x, z)| {
            let d = (x - spawn.x).abs().max((z - spawn.z).abs());
            std::cmp::Reverse(d)
        });
        targets.extend(far.into_iter().take(7));
        let mut firsts = Vec::new();
        let mut detail = Vec::new();
        for (x, z) in targets {
            let (cx, cz) = ((x >> 4) as i32, (z >> 4) as i32);
            let (_, exact) = world.fill_chunk_lod(cx, cz).expect("lod");
            let t = Instant::now();
            let cols = world.fill_chunk(cx, cz).expect("fill_chunk");
            let ms = t.elapsed().as_secs_f64() * 1e3;
            std::hint::black_box(&cols);
            detail.push(format!("{{\"chunk\": [{cx}, {cz}], \"already_built\": {exact}, \"ms\": {ms:.2}}}"));
            if !exact {
                firsts.push(ms);
            }
        }
        out.push(format!("\"cold_first_chunks\": [{}]", detail.join(", ")));
        if !firsts.is_empty() {
            out.push(summary("cold_first_chunk_unbuilt_region", firsts, "ms"));
        }
        world.cancel_builder();
    } else {
        // 1. First chunk of each built land region (region file read into the LRU).
        let mut first = Vec::new();
        for &(x, z) in &land {
            let t = Instant::now();
            let cols = world.fill_chunk((x >> 4) as i32, (z >> 4) as i32).expect("fill_chunk");
            first.push(t.elapsed().as_secs_f64() * 1e3);
            std::hint::black_box(&cols);
        }
        out.push(summary("first_chunk_of_built_region", first, "ms"));

        // 2. Warm reads: 64 x 64 chunk square (1,024 x 1,024 blocks) around spawn, 4 passes.
        let (cx0, cz0) = ((spawn.x >> 4) as i32 - 32, (spawn.z >> 4) as i32 - 32);
        for _ in 0..128 {
            std::hint::black_box(world.fill_chunk(cx0, cz0).expect("fill_chunk"));
        }
        let mut warm = Vec::with_capacity(4 * 4096);
        let mut checksum: u64 = 0;
        let t_all = Instant::now();
        for _ in 0..4 {
            for j in 0..64 {
                for i in 0..64 {
                    let t = Instant::now();
                    let cols = world.fill_chunk(cx0 + i, cz0 + j).expect("fill_chunk");
                    warm.push(t.elapsed().as_secs_f64() * 1e6);
                    for c in &cols {
                        checksum = checksum
                            .wrapping_mul(0x100_0000_01B3)
                            .wrapping_add(c.surface_y as u64 ^ ((c.water_y as u64) << 20) ^ u64::from(c.material.code()));
                    }
                }
            }
        }
        let total = t_all.elapsed().as_secs_f64();
        out.push(summary("warm_fill_chunk_square", warm, "us"));
        out.push(format!(
            "\"warm_square_chunks_per_s\": {:.0}, \"warm_square_checksum\": \"{checksum:016x}\"",
            16384.0 / total
        ));

        // 3. Scattered reads: 4,096 chunks at pseudo-random land-region positions (more
        //    regions than the LRU keeps, so region files are re-read).
        let mut state = 0x5EED_u64 ^ seed;
        let mut scattered = Vec::with_capacity(4096);
        for _ in 0..4096 {
            let (x, z) = land[(mix(&mut state) % land.len() as u64) as usize];
            let dx = (mix(&mut state) % REGION as u64) as i64 - REGION / 2;
            let dz = (mix(&mut state) % REGION as u64) as i64 - REGION / 2;
            let t = Instant::now();
            let cols = world.fill_chunk(((x + dx) >> 4) as i32, ((z + dz) >> 4) as i32).expect("fill_chunk");
            scattered.push(t.elapsed().as_secs_f64() * 1e6);
            std::hint::black_box(&cols);
        }
        out.push(summary("scattered_fill_chunk_across_regions", scattered, "us"));

        // 4. Distant-terrain tiles and single columns near spawn.
        let mut lod = Vec::new();
        for l in 0..=4u32 {
            for k in 0..64 {
                let t = Instant::now();
                let r = world.fill_lod_tile(spawn.x + i64::from(k) * (32 << l), spawn.z, l);
                lod.push(t.elapsed().as_secs_f64() * 1e6);
                let _ = std::hint::black_box(r);
            }
        }
        out.push(summary("fill_lod_tile_32x32_lod0to4", lod, "us"));
        let mut single = Vec::with_capacity(65536);
        for j in 0..256 {
            for i in 0..256 {
                let t = Instant::now();
                let c = world.column(spawn.x + i, spawn.z + j).expect("column");
                single.push(t.elapsed().as_secs_f64() * 1e9);
                std::hint::black_box(c);
            }
        }
        out.push(summary("single_column", single, "ns"));
    }
    println!("{{{}}}", out.join(", "));
}
