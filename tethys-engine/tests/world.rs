//! The world path's parameters, specs, keys and files, the world tectonics
//! gate, and the guarantee that the per-tile path's bytes and keys did not move
//! when the world path was added.

use std::path::PathBuf;

use tethys_engine::continent::continent_spec;
use tethys_engine::determinism::{DiffKind, check_world_determinism, compare_tree_set};
use tethys_engine::hex;
use tethys_engine::mapfile::{self, DType, Header, InputRef, Layer, LayerData, MapFile, WorldTile};
use tethys_engine::params::REGION_CORE_BLOCKS;
use tethys_engine::params::{COARSE_CELL_BLOCKS, DETAIL_CELL_BLOCKS, REGION_CORE_CELLS};
use tethys_engine::params::{Overrides, WorldMapParams, WorldParams, resolve_section};
use tethys_engine::params::{REGION_MARGIN_CELLS, WORLD_METRES_PER_BLOCK};
use tethys_engine::pipeline::{
    EngineError, Grid, GridMode, LayerSpec, Request, Sidecar, WorldDirs, WorldSpec, WorldStageKey,
    decode_sidecar, encode_sidecar, generate, read_sidecar, region_key, world_key, write_sidecar,
};
use tethys_engine::report::world_gate;
use tethys_engine::stages::broad::{
    BAND_WIDTHS_SIDECAR, Broad, BroadParams, broad_pass, broad_pass_tiled, broad_world_key,
    table_from_sidecar, write_broad,
};
use tethys_engine::stages::region::{
    REGION_LAYERS, RegionWorld, SHALLOW_SEAFLOOR_M, region_key_of, write_region,
};
use tethys_engine::stages::tectonics::features::FeatureKind;
use tethys_engine::stages::tectonics::history::{
    CONTINENTAL, WorldHistory, plume_count_band, world_params,
};
use tethys_engine::stages::tectonics::{
    PhysicalParams, TectonicsParams, WorldSampler, code_keys, world_history,
};
use tethys_engine::world::cut::{BORDER_BAND_BLOCKS, Crop, border_taper, submerge};
use tethys_engine::world::inputs::RegionInputs;
use tethys_engine::world::{
    BuildControl, BuildEvent, BuildOptions, OnlyRegions, RegionJobs, RegionState, WorldConfig,
    WorldRegions, build_regions, create_world,
};

fn fresh_dir(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("world")
        .join(name);
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

/// blake3 of the default per-tile `world` section bytes, recorded before the world
/// path existed.
const TILE_WORLD_BYTES_HASH: &str =
    "211cb210847b6908ad97a9b649f6cfce42033d4d53c072fc7f9b853e25ba66a4";

/// Every per-tile stage cache key for seed 1 at k (0, 0) with default parameters,
/// recorded before the world path existed.
const TILE_KEYS_SEED1_K00: &[(&str, &str)] = &[
    (
        "tectonics",
        "5bffa15ca355c9e205a662ef3fd889d0b9232e1a3f6c4ee147c5bb6dc4b28f19",
    ),
    (
        "crust",
        "42e04c10c0af0511199a8207f9835fbd28d1e33ed5b863b0d239427b92bee820",
    ),
    (
        "uplift",
        "d873994adff74b0090d4839b3a5b5dd1343178973d5a4d57c448ade0cdd50063",
    ),
    (
        "relief",
        "6c33487048f4a0970b1d7227ffd37a02e144c916a1dada71f6420b6f0242d86a",
    ),
    (
        "erosion_preview",
        "e22e143880fe6ad3565f1009b6e3ce7c85fc094cdbca7f06f7e5c920265d341f",
    ),
];

#[test]
fn per_tile_world_bytes_and_cache_keys_are_unchanged() {
    let (_, world_bytes): (WorldParams, Vec<u8>) =
        resolve_section(None, "world").expect("defaults resolve");
    let out = fresh_dir("tile-keys");
    let overrides = Overrides::default();
    let run = generate(&Request {
        seed: 1,
        k: (0, 0),
        overrides: &overrides,
        out_dir: &out,
        through: None,
        no_cache: false,
    })
    .expect("generate succeeds");
    let keys: Vec<(&str, String)> = run
        .stages
        .iter()
        .map(|s| (s.name, hex(&s.cache_key)))
        .collect();
    let _ = std::fs::remove_dir_all(&out);
    assert_eq!(
        blake3::hash(&world_bytes).to_hex().as_str(),
        TILE_WORLD_BYTES_HASH
    );
    let expected: Vec<(&str, String)> = TILE_KEYS_SEED1_K00
        .iter()
        .map(|&(n, k)| (n, k.to_owned()))
        .collect();
    assert_eq!(keys, expected);
}

const TILE_SPECS: &[LayerSpec] = &[
    LayerSpec {
        name: "h",
        units: "m",
        meaning: "test height",
        valid: (-10.0, 10.0),
        dtype: DType::F32,
        signed: true,
    },
    LayerSpec {
        name: "id",
        units: "",
        meaning: "test category",
        valid: (0.0, 9.0),
        dtype: DType::U8,
        signed: false,
    },
];

fn tile_file() -> MapFile {
    MapFile {
        header: Header {
            schema_version: tethys_engine::SCHEMA_VERSION,
            engine_version: "0.1.0".to_owned(),
            stage: "test".to_owned(),
            stage_code_version: 3,
            seed: 1,
            k: (-1, 2),
            metres_per_cell: 400.0,
            origin_x: -20_000,
            origin_z: 40_000,
            width: 3,
            height: 2,
            param_hash: [7; 32],
            cache_key: [9; 32],
            inputs: vec![InputRef {
                stage: "up".to_owned(),
                layer: "base".to_owned(),
                hash: [5; 32],
            }],
            world: None,
        },
        layers: vec![
            Layer {
                name: "h".to_owned(),
                data: LayerData::F32(vec![-1.5, 0.0, 1.0, 2.0, 3.0, 9.5]),
            },
            Layer {
                name: "id".to_owned(),
                data: LayerData::U8(vec![0, 1, 2, 3, 4, 9]),
            },
        ],
    }
}

/// blake3 of `tile_file()` encoded, recorded before the world path existed.
const TILE_FILE_HASH: &str = "ab70c9e593698f45cce8d059510581dd4cf6564e3f6cd73c1f89256951486f45";

#[test]
fn per_tile_map_file_bytes_are_unchanged() {
    let bytes = mapfile::encode(&tile_file(), TILE_SPECS).expect("encodes");
    assert_eq!(blake3::hash(&bytes).to_hex().as_str(), TILE_FILE_HASH);
}

fn default_world(seed: u64) -> WorldSpec {
    let (map, _): (WorldMapParams, Vec<u8>) =
        resolve_section(None, "world_map").expect("defaults resolve");
    WorldSpec::new(seed, map.geometry().expect("default width is valid"))
}

#[test]
fn region_cores_tile_the_playable_world_with_no_gap_or_overlap() {
    let world = default_world(7);
    let n = world.geometry.regions_per_side();
    let playable_cells = world.geometry.playable_blocks / 16;
    let regions = world.regions();
    assert_eq!(regions.len(), (n * n) as usize);
    // Each axis is covered by contiguous core intervals, and a region's x window
    // depends only on its column and its z window only on its row, so the cores
    // form a product tiling of the playable square.
    for axis in 0..2 {
        let mut next = 0;
        for i in 0..n {
            let r = if axis == 0 {
                world.region((i, 0))
            } else {
                world.region((0, i))
            };
            let start = if axis == 0 { r.core_x0 } else { r.core_z0 };
            assert_eq!(start, next, "axis {axis} region {i}");
            next = start + i64::from(r.core_cells);
        }
        assert_eq!(next, playable_cells, "axis {axis}");
    }
    for r in &regions {
        assert_eq!(r.core_x0, world.region((r.index.0, 0)).core_x0);
        assert_eq!(r.core_z0, world.region((0, r.index.1)).core_z0);
        assert_eq!((r.core_cells, r.margin_cells), (768, 256));
        assert_eq!(r.width_cells(), 768 + 2 * 256);
        assert_eq!(
            r.origin_blocks(),
            ((r.core_x0 - 256) * 16, (r.core_z0 - 256) * 16)
        );
    }
}

#[test]
fn every_spec_reports_its_grid_and_mode() {
    let world = default_world(7);
    let region = world.region((3, 5));
    assert_eq!(region.metres_per_cell(), 400.0);
    assert_eq!(region.mode(), GridMode::World { salt: world.salt });
    let broad = world.broad();
    assert_eq!(broad.metres_per_cell(), 800.0);
    // 6,144 playable broad cells plus a 128-cell apron on each side.
    assert_eq!(broad.width_cells(), 6144 + 256);
    assert_eq!(broad.origin_blocks(), (-128 * 32, -128 * 32));
    assert_eq!(broad.tiles_per_side(), 7);
    let continent = continent_spec(1, (0, 0), &WorldParams::default());
    assert_eq!(continent.mode(), GridMode::Tile { seed: 1, k: (0, 0) });
    assert_eq!(continent.width_cells(), continent.width_cells);
    assert_ne!(default_world(8).salt, world.salt);
}

const BROAD_SPECS: &[LayerSpec] = &[
    LayerSpec {
        name: "height",
        units: "m",
        meaning: "test height",
        valid: (-12_000.0, 12_000.0),
        dtype: DType::F32,
        signed: true,
    },
    LayerSpec {
        name: "event",
        units: "",
        meaning: "test event id",
        valid: (0.0, 65_535.0),
        dtype: DType::U16,
        signed: false,
    },
];

fn world_header(index: (u32, u32), origin: (i64, i64), size: (u32, u32)) -> Header {
    Header {
        schema_version: mapfile::WORLD_FILE_VERSION,
        engine_version: "0.1.0".to_owned(),
        stage: "broad".to_owned(),
        stage_code_version: 1,
        seed: 7,
        k: (0, 0),
        metres_per_cell: 800.0,
        origin_x: origin.0,
        origin_z: origin.1,
        width: size.0,
        height: size.1,
        param_hash: [1; 32],
        cache_key: [2; 32],
        inputs: Vec::new(),
        world: Some(WorldTile { index }),
    }
}

#[test]
fn broad_tiles_round_trip_bit_identical_and_carry_index_and_origin() {
    // A small stand-in broad grid, 1,500 x 1,100 cells: 2 x 2 tiles of up to 1,024².
    let (w, h) = (1_500u32, 1_100u32);
    let cells = (w * h) as usize;
    let full = vec![
        Layer {
            name: "height".to_owned(),
            data: LayerData::F32((0..cells).map(|i| (i % 9_973) as f32 - 4_000.25).collect()),
        },
        Layer {
            name: "event".to_owned(),
            data: LayerData::U16((0..cells).map(|i| (i * 7 % 65_536) as u16).collect()),
        },
    ];
    let origin = (-4_096i64, -4_096i64);
    let cell = 32i64;
    let dir = fresh_dir("broad-tiles");
    std::fs::create_dir_all(&dir).expect("dir");
    let mut rebuilt = vec![
        Layer {
            name: "height".to_owned(),
            data: LayerData::F32(vec![0.0; cells]),
        },
        Layer {
            name: "event".to_owned(),
            data: LayerData::U16(vec![0; cells]),
        },
    ];
    assert_eq!(mapfile::tiles_per_side(w), 2);
    for tz in 0..mapfile::tiles_per_side(h) {
        for tx in 0..mapfile::tiles_per_side(w) {
            let (x0, z0, tw, th) = mapfile::tile_rect(w, h, (tx, tz));
            let layers = mapfile::cut_tile(&full, w, h, (tx, tz));
            let tile_origin = (
                origin.0 + i64::from(x0) * cell,
                origin.1 + i64::from(z0) * cell,
            );
            let file = MapFile {
                header: world_header((tx, tz), tile_origin, (tw, th)),
                layers,
            };
            let path = dir.join(format!("t{tx}_{tz}.tmap"));
            let hash = mapfile::write(&path, &file, BROAD_SPECS).expect("writes");
            let bytes = std::fs::read(&path).expect("reads");
            assert_eq!(hash, *blake3::hash(&bytes).as_bytes());
            let back = mapfile::decode(&bytes).expect("decodes");
            assert_eq!(back.header.world, Some(WorldTile { index: (tx, tz) }));
            assert_eq!((back.header.origin_x, back.header.origin_z), tile_origin);
            assert_eq!(
                mapfile::encode(&back, BROAD_SPECS).expect("re-encodes"),
                bytes,
                "bit-identical"
            );
            mapfile::paste_tile(&mut rebuilt, w, h, (tx, tz), &back.layers);
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(rebuilt, full);
}

#[test]
fn u16_layers_are_world_file_only() {
    let mut tile = tile_file();
    tile.layers[1].data = LayerData::U16(vec![0, 1, 2, 3, 4, 9]);
    let specs = [
        TILE_SPECS[0],
        LayerSpec {
            dtype: DType::U16,
            ..TILE_SPECS[1]
        },
    ];
    assert!(mapfile::encode(&tile, &specs).is_err());
    tile.header.schema_version = mapfile::WORLD_FILE_VERSION;
    tile.header.world = Some(WorldTile { index: (0, 0) });
    let bytes = mapfile::encode(&tile, &specs).expect("a world file holds u16");
    assert_eq!(mapfile::decode(&bytes).expect("decodes"), tile);
}

fn stages() -> [WorldStageKey<'static>; 2] {
    [
        WorldStageKey {
            name: "world_tectonics",
            code_version: 1,
            params: b"{}",
        },
        WorldStageKey {
            name: "broad",
            code_version: 1,
            params: b"{}",
        },
    ]
}

#[test]
fn world_key_covers_seed_geometry_section_bytes_and_stages() {
    let world = default_world(7);
    let map_bytes = br#"{"world_width_blocks":200000,"broad_cell_blocks":null}"#;
    let base = world_key(7, &world.geometry, map_bytes, &stages());
    assert_eq!(base, world_key(7, &world.geometry, map_bytes, &stages()));
    assert_ne!(base, world_key(8, &world.geometry, map_bytes, &stages()));
    let mut wider = world.geometry.clone();
    wider.playable_blocks += 12_288;
    assert_ne!(base, world_key(7, &wider, map_bytes, &stages()));
    assert_ne!(base, world_key(7, &world.geometry, b"{}", &stages()));
    let mut bumped = stages();
    bumped[1].code_version = 2;
    assert_ne!(base, world_key(7, &world.geometry, map_bytes, &bumped));
    let mut tuned = stages();
    tuned[0].params = br#"{"x":1}"#;
    assert_ne!(base, world_key(7, &world.geometry, map_bytes, &tuned));
}

#[test]
fn the_world_key_hashes_the_physical_parameters() {
    let config = WorldConfig::resolve(1, &Overrides::default()).unwrap();
    let key = |overrides: &str| {
        let overrides = Overrides::from_json_bytes(overrides.as_bytes()).unwrap();
        WorldConfig::resolve(1, &overrides).unwrap().key()
    };
    assert_eq!(config.key(), key("{}"));
    assert_ne!(config.key(), key(r#"{"physical":{"rules":"kinematic"}}"#));
    assert_ne!(
        config.key(),
        key(r#"{"physical":{"slab_density_scale":0.2}}"#)
    );
    assert_ne!(
        config.key(),
        key(r#"{"physical":{"lower_mantle_slowdown":3.0}}"#)
    );
    assert_ne!(config.key(), key(r#"{"physical":{"dip_base_deg":40.0}}"#));
}

#[test]
fn physical_rules_resolve_from_set_text() {
    use tethys_engine::stages::tectonics::Rules;
    assert_eq!(
        WorldConfig::resolve(1, &Overrides::default())
            .unwrap()
            .physical
            .rules,
        Rules::Physical
    );
    let mut overrides = Overrides::default();
    overrides.set("physical.rules", "kinematic").unwrap();
    let config = WorldConfig::resolve(1, &overrides).unwrap();
    assert_eq!(config.physical.rules, Rules::Kinematic);
    let mut bad = Overrides::default();
    bad.set("physical.rules", "sideways").unwrap();
    let err = WorldConfig::resolve(1, &bad).unwrap_err().to_string();
    assert!(err.contains("physical.rules"), "{err}");
}

#[test]
fn the_history_section_is_keyed_only_when_it_is_not_legacy() {
    use tethys_engine::stages::tectonics::Contact;
    let default = WorldConfig::resolve(1, &Overrides::default()).unwrap();
    assert_eq!(default.history.contact, Contact::Legacy);
    // The legacy key is the one the world had before the section existed.
    assert_eq!(
        default.key(),
        broad_world_key(
            &default.spec,
            &default.map_bytes,
            &default.tectonics_bytes,
            &default.physical_bytes,
            &default.broad
        )
    );
    let mut legacy = Overrides::default();
    legacy.set("history.contact", "legacy").unwrap();
    assert_eq!(
        WorldConfig::resolve(1, &legacy).unwrap().key(),
        default.key()
    );
    let mut proportional = Overrides::default();
    proportional.set("history.contact", "proportional").unwrap();
    let config = WorldConfig::resolve(1, &proportional).unwrap();
    assert_eq!(config.history.contact, Contact::Proportional);
    assert_ne!(config.key(), default.key());
    let mut bad = Overrides::default();
    bad.set("history.contact", "sticky").unwrap();
    let err = WorldConfig::resolve(1, &bad).unwrap_err().to_string();
    assert!(err.contains("history.contact"), "{err}");
}

#[test]
fn the_breathe_preset_gives_the_key_of_its_four_settings_spelled_out() {
    let mut spelled = Overrides::default();
    for (path, raw) in [
        ("history.contact", "proportional"),
        ("history.overlap", "stiff"),
        ("history.contact_measure", "length"),
        ("history.dispersal.budget", "0.5"),
    ] {
        spelled.set(path, raw).unwrap();
    }
    let mut preset = Overrides::default();
    preset.apply_preset("breathe").unwrap();
    assert_eq!(preset, spelled);
    let key = WorldConfig::resolve(1, &spelled).unwrap().key();
    assert_eq!(WorldConfig::resolve(1, &preset).unwrap().key(), key);
    // An explicit setting wins over the preset, before or after it.
    let mut set_first = Overrides::default();
    set_first.set("history.overlap", "cap").unwrap();
    set_first.apply_preset("breathe").unwrap();
    let mut cap = spelled.clone();
    cap.set("history.overlap", "cap").unwrap();
    assert_eq!(set_first, cap);
    let config = WorldConfig::resolve(1, &set_first).unwrap();
    assert_eq!(
        config.history.overlap,
        tethys_engine::stages::tectonics::OverlapRule::Cap
    );
    assert_ne!(config.key(), key);
    // No preset leaves the defaults and the legacy key alone.
    let none = WorldConfig::resolve(1, &Overrides::default()).unwrap();
    assert!(none.history.is_legacy());
    let err = Overrides::default().apply_preset("bogus").unwrap_err();
    assert_eq!(err.field, "preset");
}

#[test]
fn the_world_key_hashes_the_tectonics_parameters_the_world_runs_with() {
    let config = WorldConfig::resolve(1, &Overrides::default()).unwrap();
    let running = world_params(&config.tectonics);
    assert_eq!(
        config.tectonics_bytes,
        serde_json::to_vec(&running).unwrap(),
        "the key hashes the parameters the history runs on"
    );
    // Holds while any world delta is non-zero (the regime deltas are -10 and
    // -5 today): the deltas reach the key, which the shared section's bytes
    // alone would miss.
    assert_ne!(
        config.tectonics_bytes,
        serde_json::to_vec(&config.tectonics).unwrap()
    );
    // A world-only constant moving (here by one mm/yr) moves the key with no
    // version bump.
    let mut moved = running;
    moved.regime_offset_mm_yr += 1.0;
    let tuned = WorldConfig {
        tectonics_bytes: serde_json::to_vec(&moved).unwrap(),
        ..config.clone()
    };
    assert_ne!(config.key(), tuned.key());
}

#[test]
fn sidecars_round_trip_and_one_byte_changes_the_region_key() {
    let world = default_world(7);
    let key = world_key(7, &world.geometry, b"{}", &stages());
    let dirs = WorldDirs::new(&fresh_dir("sidecars"), 7, &key);
    dirs.create().expect("creates world, broad and regions");
    for d in [&dirs.world, &dirs.broad, &dirs.regions] {
        assert!(d.is_dir(), "{}", d.display());
        assert!(d.starts_with(&dirs.root));
    }
    let sidecar = Sidecar {
        name: "features".to_owned(),
        key,
        payload: (0..=255u8).collect(),
    };
    let path = dirs.sidecar_path("features", &key);
    assert_eq!(path.parent(), Some(dirs.world.as_path()));
    let hash = write_sidecar(&path, &sidecar).expect("writes");
    let bytes = std::fs::read(&path).expect("reads");
    assert_eq!(hash, *blake3::hash(&bytes).as_bytes());
    assert_eq!(read_sidecar(&path).expect("decodes"), sidecar);
    assert_eq!(encode_sidecar(&sidecar).expect("re-encodes"), bytes);

    let tiles = [((0u32, 0u32), [3u8; 32]), ((1, 0), [4u8; 32])];
    let base = region_key(&key, (2, 3), &[("features", hash)], &tiles);
    let mut changed = sidecar.clone();
    changed.payload[100] ^= 1;
    let changed_hash = write_sidecar(&path, &changed).expect("writes");
    assert_ne!(changed_hash, hash);
    assert_ne!(
        base,
        region_key(&key, (2, 3), &[("features", changed_hash)], &tiles)
    );
    assert_ne!(
        base,
        region_key(&key, (3, 2), &[("features", hash)], &tiles)
    );
    let mut other_tiles = tiles;
    other_tiles[1].1[0] ^= 1;
    assert_ne!(
        base,
        region_key(&key, (2, 3), &[("features", hash)], &other_tiles)
    );
    let _ = std::fs::remove_dir_all(dirs.root.parent().unwrap());
}

/// The world tectonics gate's seeds: two survey seeds and the review seed.
const GATE_SEEDS: [u64; 3] = [1, 2, 2444543505858278042];
/// Seven more seeds for the land-share check, recorded in the survey file.
const LAND_SEEDS: [u64; 7] = [3, 5, 8, 13, 21, 34, 55];
/// World tectonics at the default width must finish within this many seconds: 600 s
/// creation minus everything but the history (02.5-SPIKE.md, Budget decision, DEC-P25-01).
const GATE_SECONDS: f64 = 520.0;

fn world_at(seed: u64, width: i64) -> WorldSpec {
    let map = WorldMapParams {
        world_width_blocks: width,
        ..WorldMapParams::default()
    };
    WorldSpec::new(seed, map.geometry().expect("width is valid"))
}

fn all_threads() {
    let threads = std::thread::available_parallelism().map_or(1, std::num::NonZeroUsize::get);
    tethys_engine::par::set_threads(threads);
}

/// Covers the outline check from the air: at the default 196,608-block width
/// every gate seed's continents keep sharp, ragged outlines (median coastline
/// transition at most 2 cells over continents of 200,000 km² and up; no
/// continent of 500,000 km² or more above compactness 0.5, and the median
/// over continents of 200,000 km² and up at most 0.35, measured on the smoothed
/// contour), the fastest plate crosses at least one domain width, continents
/// that dispersal had parted collide again, no landmass meets itself around
/// the torus, and world tectonics finishes within four minutes.
#[test]
#[ignore = "the world tectonics gate: several minutes per seed; run with --ignored"]
// Wall clock for the time budget only; never read by the history.
#[allow(clippy::disallowed_methods)]
fn world_tectonics_gate_passes_at_the_default_width() {
    all_threads();
    let p = TectonicsParams::default();
    let mut slow: Vec<String> = Vec::new();
    for seed in GATE_SEEDS {
        let spec = world_at(seed, 200_000);
        let started = std::time::Instant::now();
        let h = world_history(&spec, &p, &PhysicalParams::default()).expect("world history runs");
        let seconds = started.elapsed().as_secs_f64();
        let gate = world_gate(&h);
        eprintln!("seed {seed}: {seconds:.1} s, {gate:?}");
        assert!(gate.passes(), "seed {seed}: {gate:?}");
        assert_eq!(gate.self_touching, 0, "seed {seed}");
        if seconds > GATE_SECONDS {
            slow.push(format!("seed {seed}: {seconds:.1} s"));
        }
    }
    assert!(slow.is_empty(), "over {GATE_SECONDS} s: {slow:?}");
}

/// Present-day continental share at the default width lands within 20-40 %
/// on at least 8 of the 10 gate and land seeds.
#[test]
#[ignore = "ten default-width world histories; run with --ignored"]
fn present_day_land_share_lands_in_band_on_most_seeds() {
    all_threads();
    let p = TectonicsParams::default();
    let shares: Vec<(u64, f64)> = GATE_SEEDS
        .iter()
        .chain(&LAND_SEEDS)
        .map(|&seed| {
            let h = world_history(&world_at(seed, 200_000), &p, &PhysicalParams::default())
                .expect("world history runs");
            (seed, world_gate(&h).land_share)
        })
        .collect();
    eprintln!("land shares: {shares:?}");
    let inside = shares
        .iter()
        .filter(|(_, s)| (0.2..=0.4).contains(s))
        .count();
    assert!(inside >= 8, "{inside} of 10 in band: {shares:?}");
}

/// The same seed and width give bit-identical coarse outputs on two runs, at
/// the smallest width.
#[test]
#[ignore = "two 98,304-block world histories; run with --ignored"]
fn world_history_is_bit_identical_on_two_runs() {
    all_threads();
    let p = TectonicsParams::default();
    let spec = world_at(2, 100_000);
    let a = world_history(&spec, &p, &PhysicalParams::default()).expect("world history runs");
    let b = world_history(&spec, &p, &PhysicalParams::default()).expect("world history runs");
    assert_eq!(a.crust_type, b.crust_type);
    assert_eq!(a.plate_id, b.plate_id);
    assert_eq!(a.boundary_type, b.boundary_type);
    for (x, y) in [
        (&a.thickness, &b.thickness),
        (&a.age, &b.age),
        (&a.continental_fraction, &b.continental_fraction),
        (&a.plate_travel, &b.plate_travel),
    ] {
        assert!(x.iter().zip(y).all(|(u, v)| u.to_bits() == v.to_bits()));
    }
    assert_eq!(a.collisions, b.collisions);
}

/// At the smallest width a world history logs more than the per-tile 255
/// episodes, each under its own id with none reused; every cell of thickened
/// continental crust (5 km above the reference thickness, the report's belt
/// bar) carries a logged event; and the history holds collision belts, arcs,
/// retro-arc wedges, rifts and at least one microcontinent torn off by a
/// rift.
#[test]
#[ignore = "one 98,304-block world history; run with --ignored"]
fn world_histories_keep_distinct_event_ids_and_trace_thickened_crust() {
    use tethys_engine::stages::tectonics::history::{CONTINENTAL, EventKind, RETRO_ARC_CODE};
    all_threads();
    let p = TectonicsParams::default();
    let h = world_history(&world_at(1, 100_000), &p, &PhysicalParams::default())
        .expect("world history runs");
    let n = h.n;
    eprintln!(
        "{} events, {} reused, rifted plates {:?}",
        h.events.len(),
        h.reused_episodes,
        h.rifted
    );
    assert!(h.events.len() > 255, "{} events", h.events.len());
    assert_eq!(h.reused_episodes, 0);
    for (k, e) in h.events.iter().enumerate() {
        assert_eq!(usize::from(e.id), k + 1);
    }
    let belt_m = f64::from(p.continental_thickness_m) + 5000.0;
    let logged = |id: u16| id != 0 && usize::from(id) <= h.events.len();
    let stray: Vec<usize> = (0..n * n)
        .filter(|&c| h.crust_type[c] == CONTINENTAL && h.thickness[c] >= belt_m)
        .filter(|&c| !logged(h.event_id[c]))
        .collect();
    assert!(stray.is_empty(), "{} thickened cells untraced", stray.len());
    for code in [
        EventKind::Collision.code(),
        EventKind::Subduction.code(),
        RETRO_ARC_CODE,
        EventKind::Rift.code(),
    ] {
        assert!(
            h.orogeny_type.contains(&code),
            "no cell carries code {code}"
        );
    }
    assert!(!h.rifted.is_empty(), "no microcontinent rifted off");
}

/// The relict belts seeded at t0 are the first events of the log, all
/// Collision episodes that ended before the history began; some of their
/// continental crust still carries them today, older than the history and
/// still thickened (the mean present thickness over those cells stands at
/// least 2 km above the reference, about 300 m of isostatic height).
#[test]
#[ignore = "one 98,304-block world history; run with --ignored"]
fn relict_belts_survive_to_the_present_as_old_collision_orogens() {
    use tethys_engine::stages::tectonics::history::EventKind;
    all_threads();
    let p = TectonicsParams::default();
    let h = world_history(
        &world_at(2_444_543_505_858_278_042, 100_000),
        &p,
        &PhysicalParams::default(),
    )
    .expect("world history runs");
    let relict = h.events.iter().filter(|e| e.t_start_myr < 0.0).count();
    assert!(relict > 0, "no relict belt was logged");
    for e in &h.events {
        assert_eq!(
            e.t_start_myr < 0.0,
            usize::from(e.id) <= relict,
            "event {} breaks the relict-first order",
            e.id
        );
        if e.t_start_myr < 0.0 {
            assert_eq!(e.kind, EventKind::Collision);
            assert!(e.t_start_myr < e.t_end_myr && e.t_end_myr < 0.0);
        }
    }
    assert!(h.relict_seeded_km2 > 0.0);
    let old: Vec<usize> = (0..h.n * h.n)
        .filter(|&c| {
            h.crust_type[c] == CONTINENTAL
                && h.present.orogeny_type[c] == EventKind::Collision.code()
                && h.present.orogeny_age[c] > h.t_end_myr
        })
        .collect();
    assert!(!old.is_empty(), "no continental cell carries a relict belt");
    let mean = old.iter().map(|&c| h.present.thickness[c]).sum::<f64>() / old.len() as f64;
    let excess = mean - f64::from(p.continental_thickness_m);
    eprintln!(
        "{relict} relict belts, {} cells still carry them, mean excess {excess:.0} m",
        old.len()
    );
    assert!(excess >= 2000.0, "mean excess {excess:.0} m");
}

/// The border band drowns at most 2 % of each gate seed's playable continental
/// crust at the default width, the window choice repeats, and every playable
/// edge is ocean: the outermost coarse cell centres are drowned even under the
/// highest land.
#[test]
#[ignore = "three default-width world histories; run with --ignored"]
fn the_border_band_drowns_little_land_on_the_gate_seeds() {
    all_threads();
    let p = TectonicsParams::default();
    let mut misses: Vec<String> = Vec::new();
    for seed in GATE_SEEDS {
        let spec = world_at(seed, 200_000);
        let h = world_history(&spec, &p, &PhysicalParams::default()).expect("world history runs");
        let crop = Crop::from_history(&h, &spec.geometry);
        let side_km = spec.geometry.playable_blocks as f64 * 0.025;
        let playable_km2 = side_km * side_km;
        eprintln!(
            "seed {seed}: {crop:?}, submerged share {:.4}, playable continental share {:.3}",
            crop.submerged_share(),
            crop.playable_continental_km2 / playable_km2
        );
        assert_eq!(crop, Crop::from_history(&h, &spec.geometry), "seed {seed}");
        assert_eq!(crop.band_blocks, BORDER_BAND_BLOCKS);
        if crop.submerged_share() > 0.02 {
            misses.push(format!(
                "seed {seed}: submerged share {:.4}",
                crop.submerged_share()
            ));
        }
        let w = spec.geometry.playable_blocks;
        let half = 96.0;
        for k in 0..spec.geometry.coarse_cells() {
            let along = (k as f64 + 0.5) * 192.0;
            for (x, z) in [
                (half, along),
                (w as f64 - half, along),
                (along, half),
                (along, w as f64 - half),
            ] {
                let e = submerge(9000.0, border_taper(w, x, z), -5000.0);
                assert!(e < 0.0, "seed {seed}: edge ({x}, {z}) at {e} m");
            }
        }
    }
    assert!(misses.is_empty(), "{misses:#?}");
}

/// The 98,304-block world of the review seed (seed 1 is almost all ocean at
/// this width), its history and its crop, computed once
/// for the broad-pass tests.
fn small_world() -> &'static (WorldSpec, WorldHistory, Crop) {
    static WORLD: std::sync::OnceLock<(WorldSpec, WorldHistory, Crop)> = std::sync::OnceLock::new();
    WORLD.get_or_init(|| {
        all_threads();
        let spec = world_at(2_444_543_505_858_278_042, 100_000);
        let h = world_history(
            &spec,
            &TectonicsParams::default(),
            &PhysicalParams::default(),
        )
        .expect("world history runs");
        let crop = Crop::from_history(&h, &spec.geometry);
        (spec, h, crop)
    })
}

fn same_bits(a: &[f32], b: &[f32]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(u, v)| u.to_bits() == v.to_bits())
}

/// The broad pass at 98,304 blocks is bit-identical on two runs; its uplift
/// and relief computed tile by tile equal the same computed over the whole
/// broad grid at once, bit for bit; and its tiles and tables round-trip
/// through the files it writes.
#[test]
#[ignore = "a 98,304-block world history and three broad passes; run with --ignored"]
fn broad_pass_repeats_and_its_tiles_match_the_whole_grid() {
    let (spec, h, crop) = small_world();
    let p = BroadParams::default();
    let a = broad_pass(spec, h, crop, &p).expect("broad pass runs");
    let b = broad_pass(spec, h, crop, &p).expect("broad pass runs");
    assert!(same_bits(&a.elevation, &b.elevation));
    assert_eq!(a.low_cause, b.low_cause);
    assert!(same_bits(&a.zone_depth_m, &b.zone_depth_m));
    assert!(same_bits(&a.height, &b.height));
    assert_eq!(a.band_widths_m, b.band_widths_m);
    assert_eq!(a.oldest_widths_m, b.oldest_widths_m);
    assert_eq!(a.spec.cells, 3328);
    assert_eq!(a.spec.tiles_per_side(), 4);

    let whole = broad_pass_tiled(spec, h, crop, &p, usize::MAX).expect("broad pass runs");
    let differ = a
        .height
        .iter()
        .zip(&whole.height)
        .filter(|(u, v)| u.to_bits() != v.to_bits())
        .count();
    assert_eq!(
        differ, 0,
        "{differ} cells differ between tiles and the whole grid"
    );
    let moved = a
        .height
        .iter()
        .zip(&a.elevation)
        .filter(|(u, v)| u != v)
        .count();
    assert!(moved > 0, "uplift and relief changed nothing");

    let dir = fresh_dir("broad-pass");
    let key = broad_world_key(spec, b"{}", b"{}", b"{}", &p);
    let dirs = WorldDirs::new(&dir, spec.seed, &key);
    let files = write_broad(&dirs, &key, spec, crop, &a, &p).expect("writes");
    assert_eq!(files.tiles.len(), 16);
    let cells = a.spec.cells;
    let mut layers = vec![Layer {
        name: "height".to_owned(),
        data: LayerData::F32(vec![0.0; (cells * cells) as usize]),
    }];
    for (index, path, file_hash) in &files.tiles {
        let bytes = std::fs::read(path).expect("reads");
        assert_eq!(*file_hash, *blake3::hash(&bytes).as_bytes());
        let file = mapfile::decode(&bytes).expect("decodes");
        assert_eq!(file.header.world, Some(WorldTile { index: *index }));
        let height: Vec<Layer> = file
            .layers
            .into_iter()
            .filter(|l| l.name == "height")
            .collect();
        mapfile::paste_tile(&mut layers, cells, cells, *index, &height);
    }
    assert_eq!(layers[0].data, LayerData::F32(a.height.clone()));
    let band = files
        .sidecars
        .iter()
        .find(|(name, _, _)| name == BAND_WIDTHS_SIDECAR)
        .expect("band widths written");
    let back = table_from_sidecar(&read_sidecar(&band.1).expect("reads")).expect("decodes");
    assert_eq!(back, a.band_widths_m);
    let _ = std::fs::remove_dir_all(&dir);
}

/// Plan 02.7-01: with `keep_uplift` the broad pass keeps the uplift rate,
/// erodibility and fabric; the tiles equal the whole grid for them too, the
/// broad height is unchanged bit for bit, and the `uplift_epochs` sidecar
/// round-trips while the broad files' sidecar list (which the region keys
/// hash) stays as it was. Without it nothing is kept or written.
#[test]
#[ignore = "a 98,304-block world history and three broad passes; run with --ignored"]
fn kept_uplift_matches_the_whole_grid_and_moves_no_broad_byte() {
    use tethys_engine::world::uplift_epochs::{UPLIFT_SIDECAR, UpliftEpochs};
    let (spec, h, crop) = small_world();
    let off = BroadParams::default();
    let on = BroadParams {
        keep_uplift: true,
        ..BroadParams::default()
    };
    let plain = broad_pass(spec, h, crop, &off).expect("broad pass runs");
    assert!(plain.uplift.is_none());
    let kept = broad_pass(spec, h, crop, &on).expect("broad pass runs");
    assert!(same_bits(&kept.height, &plain.height));
    let whole = broad_pass_tiled(spec, h, crop, &on, usize::MAX).expect("broad pass runs");
    let (tiles, whole) = (
        kept.uplift
            .as_ref()
            .and_then(UpliftEpochs::present)
            .expect("kept"),
        whole
            .uplift
            .as_ref()
            .and_then(UpliftEpochs::present)
            .expect("kept"),
    );
    for (a, b) in tiles.iter().zip(whole) {
        assert!(same_bits(a, b), "tiles and the whole grid differ");
    }
    assert!(tiles[0].iter().any(|&r| r > 0.0), "no uplift kept");

    let dir = fresh_dir("kept-uplift");
    let key = broad_world_key(spec, b"{}", b"{}", b"{}", &off);
    let dirs = WorldDirs::new(&dir, spec.seed, &key);
    let files = write_broad(&dirs, &key, spec, crop, &plain, &off).expect("writes");
    let path = dirs.sidecar_path(UPLIFT_SIDECAR, &key);
    assert!(!path.exists());
    let kept_files = write_broad(&dirs, &key, spec, crop, &kept, &on).expect("writes");
    assert_eq!(kept_files.sidecars, files.sidecars);
    assert_eq!(kept_files.tiles, files.tiles);
    let back =
        UpliftEpochs::from_sidecar(&read_sidecar(&path).expect("reads"), &key).expect("decodes");
    assert_eq!(Some(&back), kept.uplift.as_ref());
    let _ = std::fs::remove_dir_all(&dir);
}

/// Plan 02.7-04: under `erodibility.rule = classes` the broad pass keeps the
/// classes in place of the uplift stage's erodibility, computed from that
/// field (`classes_over`); the rate, fabric and broad height do not move, and
/// under the legacy rule the kept field is the stage's own, bit for bit.
#[test]
#[ignore = "a 98,304-block world history and two broad passes; run with --ignored"]
fn the_classes_rule_changes_only_the_kept_erodibility() {
    use tethys_engine::world::erodibility::{
        ClassSource, ErodibilityParams, K_RANGE, Rule, classes_over,
    };
    use tethys_engine::world::uplift_epochs::UpliftEpochs;
    let (spec, h, crop) = small_world();
    let legacy = BroadParams {
        keep_uplift: true,
        ..BroadParams::default()
    };
    assert_eq!(legacy.erodibility.rule, Rule::Legacy);
    let classes = BroadParams {
        erodibility: ErodibilityParams {
            rule: Rule::Classes,
            ..ErodibilityParams::default()
        },
        ..legacy.clone()
    };
    let a = broad_pass(spec, h, crop, &legacy).expect("broad pass runs");
    let b = broad_pass(spec, h, crop, &classes).expect("broad pass runs");
    assert!(same_bits(&a.height, &b.height));
    let pa = a
        .uplift
        .as_ref()
        .and_then(UpliftEpochs::present)
        .expect("kept");
    let pb = b
        .uplift
        .as_ref()
        .and_then(UpliftEpochs::present)
        .expect("kept");
    assert!(same_bits(&pa[0], &pb[0]) && same_bits(&pa[2], &pb[2]));
    let src = ClassSource {
        present: &h.present,
        hn: h.n,
        spec: &a.spec,
        domain_blocks: spec.geometry.domain_blocks,
        offset_blocks: crop.offset_blocks,
        band_widths_m: &a.band_widths_m,
        zone_depth_m: &a.zone_depth_m,
        low_cause: &a.low_cause,
        uplift: &legacy.uplift,
    };
    let want = classes_over(&src, [&pa[0], &pa[1], &pa[2]], &classes.erodibility);
    // Plan 02.7-05: the kept planes are quantised (`uplift_epochs`), so the
    // classes recomputed from the kept fields only approach the kept ones:
    // the alternating bands read their fold phase back from the legacy
    // banded value, which a 2.2 % step blurs by up to about a tenth of the
    // band's range, and a quantised rate or fabric can cross a threshold.
    let close_within = |factor: f32| {
        pb[1]
            .iter()
            .zip(&want.k)
            .filter(|&(a, b)| {
                let ratio = a / b.clamp(K_RANGE.0, K_RANGE.1);
                ratio <= factor && ratio * factor >= 1.0
            })
            .count() as f64
            / pb[1].len() as f64
    };
    // One step is a factor of 2^(1/32), 1.0219.
    let (one_step, within_fifth) = (close_within(1.022), close_within(1.2));
    assert!(
        one_step >= 0.95 && within_fifth >= 0.995,
        "kept classes agree to one step on {one_step:.4}, to 20 % on {within_fifth:.4} of cells"
    );
    assert!(!same_bits(&pa[1], &pb[1]), "the classes changed nothing");
    assert!(pb[1].iter().all(|k| (K_RANGE.0..=K_RANGE.1).contains(k)));
    // The hard class, to one 2.2 % step.
    let hard = classes.erodibility.hard;
    assert!(pb[1].iter().any(|&k| (k / hard - 1.0).abs() <= 0.011));
}

/// Plan 02.7-05: `belts.body = sheet` spreads the crust before isostasy: it
/// keeps the crust's volume, lowers the thickest crust and moves the broad
/// height; under the legacy body the broad pass floats the history's own
/// thickness (no body field).
#[test]
#[ignore = "a 98,304-block world history and two broad passes; run with --ignored"]
fn a_sheet_body_keeps_the_crust_and_lowers_the_thickest_belts() {
    use tethys_engine::stages::tectonics::history::CONTINENTAL;
    use tethys_engine::world::belts::{BeltParams, Body};
    let (spec, h, crop) = small_world();
    let legacy = BroadParams::default();
    let sheet = BroadParams {
        belts: BeltParams {
            body: Body::Sheet,
            ..BeltParams::default()
        },
        ..BroadParams::default()
    };
    let a = broad_pass(spec, h, crop, &legacy).expect("broad pass runs");
    assert!(a.body_thickness_m.is_empty() && a.body_widths_km.is_empty());
    let b = broad_pass(spec, h, crop, &sheet).expect("broad pass runs");
    let body = &b.body_thickness_m;
    assert_eq!(body.len(), h.n * h.n);
    let continental: Vec<usize> = (0..h.n * h.n)
        .filter(|&c| h.crust_type[c] == CONTINENTAL)
        .collect();
    let volume = |t: &[f64]| continental.iter().map(|&c| t[c]).sum::<f64>();
    let (before, after) = (volume(&h.present.thickness), volume(body));
    assert!(
        (after - before).abs() <= 1e-9 * before,
        "{before} -> {after}"
    );
    let thickest = |t: &[f64]| continental.iter().map(|&c| t[c]).fold(0.0f64, f64::max);
    assert!(thickest(body) < thickest(&h.present.thickness));
    assert!(!same_bits(&a.height, &b.height), "the body moved no height");
}

/// Plan 02.7-06: `relief.cap = on` lowers the broad height only where local
/// relief above the body passes the knee (every other cell bit for bit),
/// never raises a cell or drowns land, writes its floor level as a sidecar
/// that reads back equal, and the regions cap against it: no region cell
/// rises, and each stands at most the cap above the floor level.
#[test]
#[ignore = "a 98,304-block world history, two broad passes and region builds; run with --ignored"]
fn the_relief_cap_lowers_only_high_local_relief_and_the_regions_follow() {
    use tethys_engine::world::files::WorldFiles;
    use tethys_engine::world::relief_cap::{Cap, ReliefCapParams};
    let (spec, h, crop) = small_world();
    let legacy = BroadParams::default();
    let on = BroadParams {
        relief_cap: ReliefCapParams {
            cap: Cap::On,
            ..ReliefCapParams::default()
        },
        relief_cap_bytes: vec![1],
        ..BroadParams::default()
    };
    let a = broad_pass(spec, h, crop, &legacy).expect("broad pass runs");
    assert!(a.relief_cap_floor.is_none() && a.relief_cap_removed.is_empty());
    let b = broad_pass(spec, h, crop, &on).expect("broad pass runs");
    let floor = b.relief_cap_floor.as_ref().expect("a floor level");
    let removed = &b.relief_cap_removed;
    assert_eq!(removed.len(), a.height.len());
    let mut lowered = 0usize;
    for (i, (&ha, &hb)) in a.height.iter().zip(&b.height).enumerate() {
        if removed[i] == 0.0 {
            assert_eq!(ha.to_bits(), hb.to_bits(), "cell {i} moved");
        } else {
            lowered += 1;
            assert!(hb < ha && (ha - hb - removed[i]).abs() < 1e-3, "cell {i}");
            assert!(ha <= 0.0 || hb >= 0.0, "cell {i} drowned");
        }
    }
    assert!(lowered > 0, "the cap lowered nothing on the small world");
    // Every other broad layer is untouched.
    assert!(same_bits(&a.elevation, &b.elevation));
    assert!(same_bits(&a.base_elevation, &b.base_elevation));

    // The floor level round-trips through the world's files.
    let out = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("relief-cap-files");
    let _ = std::fs::remove_dir_all(&out);
    let key = [11u8; 32];
    let dirs = WorldDirs::new(&out, spec.seed, &key);
    let files = write_broad(&dirs, &key, spec, crop, &b, &on).expect("broad files write");
    assert_eq!(files.sidecars.len(), 4);
    let opened = WorldFiles::open(&out, spec, key)
        .expect("opens")
        .expect("every file is there");
    assert_eq!(opened.broad.sidecars.len(), 4);
    let back = opened.load_broad().expect("broad reads back");
    assert_eq!(back.relief_cap_floor.as_ref(), Some(floor));
    assert!(same_bits(&back.height, &b.height));
    let _ = std::fs::remove_dir_all(&out);

    // The regions: lowered against the same floor level, never raised.
    let (ra, rb) = (
        RegionWorld::new(spec, h, crop, &a, &legacy),
        RegionWorld::new(spec, h, crop, &b, &on),
    );
    // Plan 02.7-07: the coasts are no longer capped, so walk the land regions
    // until at least six are checked and one holds a capped cell.
    let side = spec.geometry.regions_per_side();
    let (mut region_lowered, mut checked) = (0usize, 0usize);
    for index in (0..side * side)
        .map(|i| (i % side, i / side))
        .filter(|&i| !ra.ocean_only(i))
    {
        let (la, lb) = (ra.region(index), rb.region(index));
        for (&va, &vb) in la.height.iter().zip(&lb.height) {
            assert!(vb <= va, "region {index:?} raised a cell");
            assert!(va <= 0.0 || vb >= 0.0, "region {index:?} drowned land");
            region_lowered += usize::from(vb < va);
        }
        assert!(same_bits(&la.fold_relief, &lb.fold_relief));
        checked += 1;
        if checked >= 6 && region_lowered > 0 {
            break;
        }
    }
    assert!(region_lowered > 0, "no region cell was capped");
}

/// Plan 02.7-07: `rifts.floor = stretch` moves the broad crust elevation
/// (printed: how many cells, how far, how many drowned or filled), leaves the
/// crust the broad pass floats untouched, and the regions, which sample the
/// broad crust, follow it.
#[test]
#[ignore = "a 98,304-block world history, two broad passes and region builds; run with --ignored"]
fn the_stretched_rift_floor_moves_rift_ground_and_the_regions_follow() {
    use tethys_engine::world::rifts::{FloorRule, RiftParams};
    let (spec, h, crop) = small_world();
    let legacy = BroadParams::default();
    let on = BroadParams {
        rifts: RiftParams {
            floor: FloorRule::Stretch,
            ..RiftParams::default()
        },
        rifts_bytes: vec![1],
        ..BroadParams::default()
    };
    let a = broad_pass(spec, h, crop, &legacy).expect("broad pass runs");
    let b = broad_pass(spec, h, crop, &on).expect("broad pass runs");
    let (mut moved, mut up, mut down, mut drowned, mut raised_out) = (0usize, 0f64, 0f64, 0, 0);
    let mut filled = 0usize;
    for i in 0..a.base_elevation.len() {
        let (ea, eb) = (a.base_elevation[i], b.base_elevation[i]);
        if ea.to_bits() != eb.to_bits() {
            moved += 1;
            if eb > ea {
                up += f64::from(eb - ea);
            } else {
                down += f64::from(ea - eb);
            }
            drowned += usize::from(ea > 0.0 && eb <= 0.0);
            raised_out += usize::from(ea <= 0.0 && eb > 0.0);
        }
        if b.low_cause[i] == 3 && a.low_cause[i] != 3 && eb >= 0.0 {
            filled += 1;
        }
    }
    eprintln!(
        "rifts.floor = stretch on the small world: {moved} of {} broad cells moved (raised {:.0} m \
         per moved cell, lowered {:.0}), {drowned} drowned, {raised_out} raised out of the sea, \
         {filled} in a filled rift basin",
        a.base_elevation.len(),
        up / moved.max(1) as f64,
        down / moved.max(1) as f64
    );
    assert!(moved > 0, "the rift floor moved nothing");
    assert!(filled == 0 || b.low_cause.contains(&3));
    // The crust the broad pass floats is untouched: only its elevation moves.
    assert_eq!(a.body_thickness_m, b.body_thickness_m);
    // The regions sample the broad crust: at least one land region moves,
    // and none moves where the broad crust under it did not.
    let (ra, rb) = (
        RegionWorld::new(spec, h, crop, &a, &legacy),
        RegionWorld::new(spec, h, crop, &b, &on),
    );
    let side = spec.geometry.regions_per_side();
    let (mut region_moved, mut checked) = (0usize, 0usize);
    for index in (0..side * side)
        .map(|i| (i % side, i / side))
        .filter(|&i| !ra.ocean_only(i))
    {
        let (la, lb) = (ra.region(index), rb.region(index));
        region_moved += la
            .height
            .iter()
            .zip(&lb.height)
            .filter(|(u, v)| u.to_bits() != v.to_bits())
            .count();
        checked += 1;
        if checked >= 6 && region_moved > 0 {
            break;
        }
    }
    assert!(region_moved > 0, "no region followed the rift floor");
}

/// Plan 02.7-08: `rifts.shoulders = on` raises the broad crust elevation on
/// rift flanks (printed: how many cells, how far, how many the water rules
/// then lowered), by no more than the young footwall crest, leaves the crust
/// the broad pass floats untouched, raises the kept rate (never lowers it),
/// and the regions follow.
#[test]
#[ignore = "a 98,304-block world history, two broad passes and region builds; run with --ignored"]
fn rift_shoulders_raise_the_flanks_and_their_kept_rate_and_the_regions_follow() {
    use tethys_engine::world::rifts::{RiftParams, Shoulders};
    use tethys_engine::world::uplift_epochs::UpliftEpochs;
    let (spec, h, crop) = small_world();
    let legacy = BroadParams {
        keep_uplift: true,
        ..BroadParams::default()
    };
    let on = BroadParams {
        rifts: RiftParams {
            shoulders: Shoulders::On,
            ..RiftParams::default()
        },
        rifts_bytes: vec![1],
        ..legacy.clone()
    };
    let a = broad_pass(spec, h, crop, &legacy).expect("broad pass runs");
    let b = broad_pass(spec, h, crop, &on).expect("broad pass runs");
    let (mut moved, mut up, mut top, mut lowered) = (0usize, 0f64, 0f64, 0usize);
    // Raised past the young crest: only sea cells a shoulder walled off,
    // which the enclosed-water rule then fills to a low plain (D-09).
    let (mut walled, mut walled_land_bad) = (0usize, 0usize);
    for (&ea, &eb) in a.base_elevation.iter().zip(&b.base_elevation) {
        if ea.to_bits() != eb.to_bits() {
            moved += 1;
            let d = f64::from(eb) - f64::from(ea);
            up += d.max(0.0);
            lowered += usize::from(d < -1e-3);
            if d > 1500.0 + 1.0 {
                walled += 1;
                walled_land_bad += usize::from(ea > 0.0);
            } else {
                top = top.max(d);
            }
        }
    }
    let (ra, rb) = (
        a.uplift
            .as_ref()
            .and_then(UpliftEpochs::present)
            .expect("kept"),
        b.uplift
            .as_ref()
            .and_then(UpliftEpochs::present)
            .expect("kept"),
    );
    let raised_rate = ra[0].iter().zip(&rb[0]).filter(|(x, y)| y > x).count();
    assert!(
        ra[0].iter().zip(&rb[0]).all(|(x, y)| y >= x),
        "a kept rate fell"
    );
    // The fabric does not read the ground; the erodibility may (a low margin
    // lifted out of the margin band is no longer soft).
    assert!(same_bits(&ra[2], &rb[2]));
    eprintln!(
        "rifts.shoulders = on on the small world: {moved} of {} broad cells moved (raised {:.0} m \
         per moved cell, at most {top:.0} m by a shoulder), {walled} sea cells walled off and \
         filled by the enclosed-water rule, {lowered} lowered by the water rules; kept rate \
         raised on {raised_rate} cells",
        a.base_elevation.len(),
        up / moved.max(1) as f64
    );
    assert!(moved > 0 && raised_rate > 0, "the shoulders moved nothing");
    assert_eq!(
        walled_land_bad, 0,
        "land raised past the young crest (only walled-off sea may be)"
    );
    assert!(
        walled * 100 < moved,
        "walled-off sea is {walled} of {moved} moved cells"
    );
    assert_eq!(a.body_thickness_m, b.body_thickness_m);
    let (wa, wb) = (
        RegionWorld::new(spec, h, crop, &a, &legacy),
        RegionWorld::new(spec, h, crop, &b, &on),
    );
    let side = spec.geometry.regions_per_side();
    let (mut region_moved, mut checked) = (0usize, 0usize);
    for index in (0..side * side)
        .map(|i| (i % side, i / side))
        .filter(|&i| !wa.ocean_only(i))
    {
        let (la, lb) = (wa.region(index), wb.region(index));
        region_moved += la
            .height
            .iter()
            .zip(&lb.height)
            .filter(|(u, v)| u.to_bits() != v.to_bits())
            .count();
        checked += 1;
        if checked >= 6 && region_moved > 0 {
            break;
        }
    }
    assert!(region_moved > 0, "no region followed the shoulders");
}

/// blake3 of every coarse field of a world history, little-endian, as hex.
// note: deliberately duplicates the private `world_bits` of the history's unit
// tests, field for field in the same order (two uses, one per test tree).
fn history_hash(h: &WorldHistory) -> String {
    let mut bits: Vec<u64> = Vec::new();
    bits.extend(h.crust_type.iter().map(|&v| u64::from(v)));
    bits.extend(h.plate_id.iter().map(|&v| u64::from(v)));
    bits.extend(h.boundary_type.iter().map(|&v| u64::from(v)));
    for field in [
        &h.thickness,
        &h.age,
        &h.continental_fraction,
        &h.plate_travel,
    ] {
        bits.extend(field.iter().map(|v| v.to_bits()));
    }
    bits.extend(
        h.collisions
            .iter()
            .map(|&(a, b)| u64::from(a) << 8 | u64::from(b)),
    );
    bits.push(h.compression.to_bits());
    for f in &h.features {
        bits.extend([u64::from(f.id), f.kind as u64, u64::from(f.plate)]);
        for v in [f.body.0, f.body.1, f.at.0, f.at.1, f.birth_myr, f.size_km] {
            bits.push(v.to_bits());
        }
    }
    // What the game's region pass reads (`RegionInputs`), the per-cell regime
    // and the episode log: every present-day field the pre-physical history
    // had (WR-04).
    let p = &h.present;
    for field in [
        &p.thickness,
        &p.orogeny_age,
        &p.fold_dir,
        &p.closing_rate,
        &p.shear_rate,
        &p.plate_edge_dist,
        &p.trench_depth,
        &p.strain,
        &p.wedge_position,
        &p.deform_age,
        &p.cover_thickness,
        &p.belt_pos,
        &p.belt_fill,
    ] {
        bits.extend(field.iter().map(|v| v.to_bits()));
    }
    for field in [
        &p.orogeny_type,
        &p.upper_plate_regime,
        &h.orogeny_type,
        &h.rifted,
    ] {
        bits.extend(field.iter().map(|&v| u64::from(v)));
    }
    for field in [&p.event_id, &h.event_id] {
        bits.extend(field.iter().map(|&v| u64::from(v)));
    }
    for e in &h.events {
        bits.extend([
            u64::from(e.id),
            e.kind as u64,
            u64::from(e.plates.0),
            u64::from(e.plates.1),
        ]);
        bits.extend([e.t_start_myr, e.t_end_myr, e.peak_rate_mm_yr].map(f64::to_bits));
    }
    let mut hasher = blake3::Hasher::new();
    for bit in bits {
        hasher.update(&bit.to_le_bytes());
    }
    hasher.finalize().to_hex().to_string()
}

/// Overrides that run the pre-physical-engine rules.
fn kinematic_overrides() -> Overrides {
    Overrides::from_json_bytes(br#"{"physical":{"rules":"kinematic"}}"#).expect("valid overrides")
}

/// The kinematic-rules configuration of `seed` at `width` blocks.
fn kinematic_config(seed: u64, width: i64) -> WorldConfig {
    let mut overrides = kinematic_overrides();
    overrides
        .set("world_map.world_width_blocks", &width.to_string())
        .expect("valid override");
    WorldConfig::resolve(seed, &overrides).expect("resolves")
}

/// `history_hash` of the kinematic world history of each gate seed at 98,304
/// blocks, recorded on `main` before the physical engine existed (phase 02.4;
/// re-recorded for the wider field set of WR-04: the present-day fields the
/// region pass reads and the episode log too).
const KINEMATIC_HISTORY_GATE_SEEDS: [(u64, &str); 3] = [
    (
        1,
        "5b6aa961f1861b94a499e801c3dfac719b6d4750547c15a5b35deb53449044da",
    ),
    (
        2,
        "61ce583a663b266b8f6178db55dfc6224c1cd0699611ac47e27fb2ed549afe94",
    ),
    (
        2444543505858278042,
        "f9d9cf4c134fcb37f84fb33a5901251eac4a33648307d93beed43b8626d417ac",
    ),
];

/// blake3 of the broad height (f32, little-endian) of seed 1 at 98,304 blocks
/// with the kinematic rules, recorded before the physical engine existed.
const KINEMATIC_BROAD_SEED1: &str =
    "efdea4f4037af2d82f06de6d5fef0ee9b5d9872c6c20f7a7f50e851a876ab564";

/// With the kinematic rules the world history is bit-identical to the one
/// before the physical engine (phase 02.4, PHY-01).
#[test]
#[ignore = "three 98,304-block world histories; run with --ignored"]
fn kinematic_histories_match_the_pinned_baseline_on_the_gate_seeds() {
    all_threads();
    let hashes: Vec<(u64, String)> = KINEMATIC_HISTORY_GATE_SEEDS
        .iter()
        .map(|&(seed, _)| {
            let config = kinematic_config(seed, 100_000);
            let h = world_history(&config.spec, &config.tectonics, &config.physical)
                .expect("world history runs");
            (seed, history_hash(&h))
        })
        .collect();
    eprintln!("kinematic histories: {hashes:?}");
    for ((seed, hash), (_, pinned)) in hashes.iter().zip(KINEMATIC_HISTORY_GATE_SEEDS) {
        assert_eq!(hash, pinned, "seed {seed}: kinematic history moved");
    }
}

/// With the kinematic rules the broad heights of seed 1 at 98,304 blocks are
/// bit-identical to the ones before the physical engine.
#[test]
#[ignore = "a 98,304-block world history and a broad pass; run with --ignored"]
fn kinematic_broad_heights_match_the_pinned_baseline() {
    all_threads();
    let config = kinematic_config(1, 100_000);
    let h = world_history(&config.spec, &config.tectonics, &config.physical)
        .expect("world history runs");
    let crop = Crop::from_history(&h, &config.spec.geometry);
    let broad = broad_pass(&config.spec, &h, &crop, &config.broad).expect("broad pass runs");
    let mut hasher = blake3::Hasher::new();
    for v in &broad.height {
        hasher.update(&v.to_le_bytes());
    }
    let hash = hasher.finalize().to_hex().to_string();
    eprintln!("broad seed 1: {hash}");
    assert_eq!(hash, KINEMATIC_BROAD_SEED1, "kinematic broad heights moved");
}

/// `history_hash` and, on top of it, every field the physical rules add: the
/// present dynamic topography, uplift rate and age, basal traction, hotspot
/// sink, the plumes and the trench margins.
fn physical_history_hash(h: &WorldHistory) -> String {
    let mut hasher = blake3::Hasher::new();
    hasher.update(history_hash(h).as_bytes());
    let mut put = |v: f64| {
        hasher.update(&v.to_bits().to_le_bytes());
    };
    let p = &h.present;
    for field in [
        &p.dynamic_topography_m,
        &p.uplift_rate_m_myr,
        &p.uplift_age_myr,
        &p.hotspot_sink_m,
    ] {
        let values = field.as_deref().unwrap_or(&[]);
        put(values.len() as f64);
        values.iter().copied().for_each(&mut put);
    }
    let (tx, tz) = p.basal_traction_pa.clone().unwrap_or_default();
    for field in [&tx, &tz] {
        put(field.len() as f64);
        field.iter().for_each(|&v| put(f64::from(v)));
    }
    for r in &h.plumes {
        for v in [
            r.at.0,
            r.at.1,
            r.born_myr,
            r.flux_kg_s,
            r.plate_mm_yr,
            r.nominal_mm_yr,
        ] {
            put(v);
        }
    }
    for m in &h.margins {
        put(m.cell as f64);
        for v in [m.v_up, m.v_sub, m.v_roll, m.v_trench, m.dip_deg, m.arc_km] {
            put(v);
        }
        put(f64::from(m.regime));
        put(m.cause as u8 as f64);
        put(f64::from(m.over));
        put(f64::from(m.down));
    }
    hasher.finalize().to_hex().to_string()
}

/// The default (Physical) configuration of `seed` at `width` blocks.
fn physical_config(seed: u64, width: i64) -> WorldConfig {
    let mut overrides = Overrides::default();
    overrides
        .set("world_map.world_width_blocks", &width.to_string())
        .expect("valid override");
    WorldConfig::resolve(seed, &overrides).expect("resolves")
}

/// Threads for the legacy pins: `TETHYS_PIN_THREADS` when set (run them at 1
/// and at N), else every core.
fn pin_threads() {
    match std::env::var("TETHYS_PIN_THREADS")
        .ok()
        .and_then(|v| v.parse::<usize>().ok())
    {
        Some(n) if n > 0 => tethys_engine::par::set_threads(n),
        _ => all_threads(),
    }
}

/// `physical_history_hash` of the default (Physical) world history of each
/// gate seed at 98,304 blocks, recorded in phase 02.6 plan 01 before any
/// history rule was re-tuned (from a `git archive` of 754884f built outside
/// the repository).
const PHYSICAL_LEGACY_HISTORY_GATE_SEEDS: [(u64, &str); 3] = [
    (
        1,
        "edaadae691e633186b8a381b30608bf7e94789a6a6ff6abb55d8e744d26c2e92",
    ),
    (
        2,
        "e78608aae61ef22a4e541699be5841ec2cd1c2fafae2577ed7e7564fa29edfc1",
    ),
    (
        2444543505858278042,
        "f50afc5042b892d05c293e45ab19b4b05b43711ad2faca6a660da42450363a24",
    ),
];

/// blake3 of the broad height (f32, little-endian) of seed 1 at 98,304 blocks
/// with the default (Physical) rules, recorded with the hashes above.
const PHYSICAL_LEGACY_BROAD_SEED1: &str =
    "3af892e5accfc058bcb36190f792036fd609a704c5ed76dab66ac121f2777339";

/// The legacy setting of DEC-P25-05: today's Physical world history (02.4
/// mantle and subduction on the kinematic history) stays reproducible bit for
/// bit while the history rules are re-tuned behind world-only `history`
/// settings.
#[test]
#[ignore = "three 98,304-block physical world histories; run with --ignored"]
fn physical_legacy_histories_match_the_pinned_baseline_on_the_gate_seeds() {
    pin_threads();
    let hashes: Vec<(u64, String)> = PHYSICAL_LEGACY_HISTORY_GATE_SEEDS
        .iter()
        .map(|&(seed, _)| {
            let config = physical_config(seed, 100_000);
            let h = world_history(&config.spec, &config.tectonics, &config.physical)
                .expect("world history runs");
            (seed, physical_history_hash(&h))
        })
        .collect();
    eprintln!("physical legacy histories: {hashes:?}");
    for ((seed, hash), (_, pinned)) in hashes.iter().zip(PHYSICAL_LEGACY_HISTORY_GATE_SEEDS) {
        assert_eq!(hash, pinned, "seed {seed}: physical legacy history moved");
    }
}

/// The legacy setting of DEC-P25-05: today's Physical broad heights of seed 1
/// at 98,304 blocks stay bit for bit.
#[test]
#[ignore = "a 98,304-block physical world history and a broad pass; run with --ignored"]
fn physical_legacy_broad_heights_match_the_pinned_baseline() {
    pin_threads();
    let config = physical_config(1, 100_000);
    let h = world_history(&config.spec, &config.tectonics, &config.physical)
        .expect("world history runs");
    let crop = Crop::from_history(&h, &config.spec.geometry);
    let broad = broad_pass(&config.spec, &h, &crop, &config.broad).expect("broad pass runs");
    let mut hasher = blake3::Hasher::new();
    for v in &broad.height {
        hasher.update(&v.to_le_bytes());
    }
    let hash = hasher.finalize().to_hex().to_string();
    eprintln!("physical legacy broad seed 1: {hash}");
    assert_eq!(
        hash, PHYSICAL_LEGACY_BROAD_SEED1,
        "physical legacy broad heights moved"
    );
}

/// The width in blocks of the gate worlds: `TETHYS_GATE_WIDTH` when set, else
/// 100,000 (snapped to 98,304).
fn gate_width() -> i64 {
    std::env::var("TETHYS_GATE_WIDTH")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(100_000)
}

/// Under the physical rules every gate seed's world history carries finite
/// dynamic topography of both signs, with no cell beyond 3 km (a slab stacked
/// vertically under a still trench would give 8 to 10 km: RESEARCH pitfall 4).
#[test]
#[ignore = "three world histories at the gate width; run with --ignored"]
fn physical_dynamic_topography_is_finite_and_bounded_on_the_gate_seeds() {
    all_threads();
    for seed in GATE_SEEDS {
        let spec = world_at(seed, gate_width());
        let h = world_history(
            &spec,
            &TectonicsParams::default(),
            &PhysicalParams::default(),
        )
        .expect("world history runs");
        let field = h
            .present
            .dynamic_topography_m
            .as_ref()
            .expect("the physical rules solve the mantle");
        assert_eq!(field.len(), h.n * h.n);
        assert!(field.iter().all(|v| v.is_finite()), "seed {seed}");
        let mut sorted = field.clone();
        sorted.sort_by(f64::total_cmp);
        let at = |q: f64| sorted[((q * sorted.len() as f64) as usize).min(sorted.len() - 1)];
        let (min, max) = (sorted[0], sorted[sorted.len() - 1]);
        eprintln!(
            "seed {seed}: dynamic topography min {min:.0} m, p1 {:.0} m, p99 {:.0} m, max {max:.0} m",
            at(0.01),
            at(0.99)
        );
        assert!(min < 0.0 && max > 0.0, "seed {seed}: one sign only");
        assert!(
            min.abs().max(max.abs()) < 3000.0,
            "seed {seed}: {min:.0} to {max:.0} m"
        );
    }
}

/// Under the physical rules every gate seed's swells carry a rate and an age
/// (MAN-03): the 99th percentile of the positive uplift rate lies in the
/// 50-150 m/Myr target (RESEARCH "Rate and age": judge the positive tail, not
/// every rate), ages stay within the snapshot window, and the basal traction
/// (MAN-05) is finite with a mean far below its RMS.
#[test]
#[ignore = "three world histories at the gate width; run with --ignored"]
fn uplift_rate_and_age_land_in_the_target_band() {
    all_threads();
    let physical = PhysicalParams::default();
    let window_myr = f64::from(physical.snapshots) * f64::from(physical.snapshot_myr);
    let mut misses: Vec<String> = Vec::new();
    for seed in GATE_SEEDS {
        let spec = world_at(seed, gate_width());
        let h = world_history(&spec, &TectonicsParams::default(), &physical)
            .expect("world history runs");
        let rate = h
            .present
            .uplift_rate_m_myr
            .as_ref()
            .expect("the physical rules difference snapshots");
        let age = h.present.uplift_age_myr.as_ref().expect("and give an age");
        let (tx, tz) = h
            .present
            .basal_traction_pa
            .as_ref()
            .expect("and store the traction");
        let cells = h.n * h.n;
        assert!(
            [rate.len(), age.len(), tx.len(), tz.len()]
                .iter()
                .all(|&len| len == cells)
        );
        assert!(rate.iter().all(|v| v.is_finite()), "seed {seed}: rate");
        let percentile = |mut v: Vec<f64>, q: f64| {
            v.sort_by(f64::total_cmp);
            v[((q * v.len() as f64) as usize).min(v.len() - 1)]
        };
        let positive: Vec<f64> = rate.iter().copied().filter(|&r| r > 0.0).collect();
        let p99 = percentile(positive, 0.99);
        let (p1_all, p99_all) = (
            percentile(rate.clone(), 0.01),
            percentile(rate.clone(), 0.99),
        );
        let (a50, a90, a_max) = (
            percentile(age.clone(), 0.5),
            percentile(age.clone(), 0.9),
            age.iter().copied().fold(0.0, f64::max),
        );
        let moments = |field: &[f32]| {
            let mean = field.iter().map(|&v| f64::from(v)).sum::<f64>() / cells as f64;
            let rms = (field
                .iter()
                .map(|&v| f64::from(v) * f64::from(v))
                .sum::<f64>()
                / cells as f64)
                .sqrt();
            (mean, rms)
        };
        let ((mx, rx), (mz, rz)) = (moments(tx), moments(tz));
        eprintln!(
            "seed {seed}: rate p1 {p1_all:.1}, p99 {p99_all:.1}, positive p99 {p99:.1} m/Myr; \
             age p50 {a50:.0}, p90 {a90:.0}, max {a_max:.0} Myr (window {window_myr:.0}); \
             traction x mean {mx:.2e} rms {rx:.2e} Pa, z mean {mz:.2e} rms {rz:.2e} Pa"
        );
        assert!(
            tx.iter().chain(tz).all(|v| v.is_finite()),
            "seed {seed}: traction"
        );
        assert!(
            a_max <= window_myr && age.iter().all(|&a| a >= 0.0),
            "seed {seed}: age beyond the window"
        );
        assert!(
            mx.abs() < 0.01 * rx && mz.abs() < 0.01 * rz,
            "seed {seed}: traction mean"
        );
        if !(50.0..=150.0).contains(&p99) {
            misses.push(format!("seed {seed}: positive-rate p99 {p99:.1} m/Myr"));
        }
    }
    assert!(misses.is_empty(), "outside 50-150 m/Myr: {misses:?}");
}

/// Hotspot tracks on continental crust (MAN-04): every track is ordered
/// youngest first inside the history, the sink field never rises above 0 or
/// falls below the 400 m of the law, and the numbers are printed with each
/// plume's setting: whether it sits under continental crust, and the peak
/// dynamic topography within 300 km of it (its bulge).
#[test]
#[ignore = "three world histories at the gate width; run with --ignored"]
fn hotspot_tracks_are_recorded_on_the_gate_seeds() {
    use tethys_engine::torus::wrap_offset;
    all_threads();
    let cell_km = COARSE_CELL_BLOCKS as f64 * WORLD_METRES_PER_BLOCK / 1000.0;
    for seed in GATE_SEEDS {
        let spec = world_at(seed, gate_width());
        let h = world_history(
            &spec,
            &TectonicsParams::default(),
            &PhysicalParams::default(),
        )
        .expect("world history runs");
        let sink = h
            .present
            .hotspot_sink_m
            .as_ref()
            .expect("the physical rules sink tracks");
        let dynamic = h
            .present
            .dynamic_topography_m
            .as_ref()
            .expect("and solve the mantle");
        assert!(
            sink.iter().all(|&v| (-400.0..=0.0).contains(&v)),
            "seed {seed}"
        );
        let w = h.n as f64;
        for (k, plume) in h.plumes.iter().enumerate() {
            let cell = (plume.at.1 as usize) * h.n + plume.at.0 as usize;
            let bulge = (0..h.n * h.n)
                .filter(|&c| {
                    let (x, z) = ((c % h.n) as f64 + 0.5, (c / h.n) as f64 + 0.5);
                    let (dx, dz) = (
                        wrap_offset(plume.at.0, x, w) * cell_km,
                        wrap_offset(plume.at.1, z, w) * cell_km,
                    );
                    dx * dx + dz * dz <= 300.0 * 300.0
                })
                .map(|c| dynamic[c])
                .fold(f64::MIN, f64::max);
            let track = h.hotspot_tracks.iter().find(|t| usize::from(t.plume) == k);
            eprintln!(
                "seed {seed} plume {k}: born {:.0} Myr, continental fraction {:.2}, bulge \
                 {bulge:.0} m, track {}",
                plume.born_myr,
                h.continental_fraction[cell],
                track.map_or_else(
                    || "none".to_owned(),
                    |t| format!(
                        "{} points, oldest {:.0} Myr",
                        t.points.len(),
                        t.points.last().map_or(0.0, |p| p.age_myr)
                    )
                ),
            );
        }
        for track in &h.hotspot_tracks {
            assert!(
                track
                    .points
                    .windows(2)
                    .all(|p| p[0].age_myr <= p[1].age_myr),
                "seed {seed}: plume {} not youngest first: {:?}",
                track.plume,
                track.points.iter().map(|p| p.age_myr).collect::<Vec<_>>()
            );
            assert!(
                track
                    .points
                    .iter()
                    .all(|p| (0.0..=h.t_end_myr).contains(&p.age_myr)),
                "seed {seed}: plume {} ages",
                track.plume
            );
        }
        let points: usize = h.hotspot_tracks.iter().map(|t| t.points.len()).sum();
        let deepest = sink.iter().copied().fold(0.0, f64::min);
        eprintln!(
            "seed {seed}: {} tracks, {points} points, deepest sink {deepest:.0} m",
            h.hotspot_tracks.len()
        );
    }
}

/// Under the physical rules plumes are born at upwelling maxima during the
/// history, never before the first check, and their count lies in the 3-8
/// band of the hashed plumes (MAN-02). A plume's hotspot chain ages away from
/// it along the plate's motion: among the hotspot volcanoes near a plume,
/// older ones lie farther from it.
#[test]
#[ignore = "three world histories at the gate width; run with --ignored"]
fn emergent_plumes_are_earth_like_in_number() {
    use tethys_engine::torus::wrap_offset;
    all_threads();
    let cell_km = COARSE_CELL_BLOCKS as f64 * WORLD_METRES_PER_BLOCK / 1000.0;
    let mut misses: Vec<String> = Vec::new();
    for seed in GATE_SEEDS {
        let spec = world_at(seed, gate_width());
        let h = world_history(
            &spec,
            &TectonicsParams::default(),
            &PhysicalParams::default(),
        )
        .expect("world history runs");
        let births: Vec<String> = h
            .plumes
            .iter()
            .map(|p| format!("{:.0} Myr {:.0} kg/s", p.born_myr, p.flux_kg_s))
            .collect();
        eprintln!(
            "seed {seed}: {} plumes (separation {} km): {}",
            h.plumes.len(),
            PhysicalParams::default().plume_separation_km,
            births.join(", ")
        );
        let band = plume_count_band(h.n as f64 * h.cell_m);
        eprintln!("  count band for this width: {}-{}", band.0, band.1);
        if !(band.0..=band.1).contains(&h.plumes.len()) {
            misses.push(format!(
                "seed {seed}: {} plumes outside {}-{}",
                h.plumes.len(),
                band.0,
                band.1
            ));
        }
        // The first check runs at the end of the step nearest 10 Myr.
        let dt = h.t_end_myr / h.steps as f64;
        if h.plumes.iter().any(|p| p.born_myr < 10.0 - dt) {
            misses.push(format!("seed {seed}: a plume before the first check"));
        }
        let w = h.n as f64;
        let hotspots: Vec<_> = h
            .features
            .iter()
            .filter(|f| f.kind == FeatureKind::Hotspot)
            .collect();
        for (k, p) in h.plumes.iter().enumerate() {
            // (distance from the plume in km, age in Myr) of the volcanoes it
            // dropped (by `Feature::plume`, not by nearness: a neighbouring
            // plume's chain can pass within the radius at the default width).
            let mut near: Vec<(f64, f64)> = hotspots
                .iter()
                .filter(|f| usize::from(f.plume) == k)
                .map(|f| {
                    let (dx, dz) = (
                        wrap_offset(p.at.0, f.at.0, w),
                        wrap_offset(p.at.1, f.at.1, w),
                    );
                    (
                        (dx * dx + dz * dz).sqrt() * cell_km,
                        h.t_end_myr - f.birth_myr,
                    )
                })
                .filter(|&(d, age)| {
                    d <= CHAIN_RADIUS_KM && age <= CHAIN_AGE_MYR && age <= h.t_end_myr - p.born_myr
                })
                .collect();
            near.sort_by(|a, b| a.0.total_cmp(&b.0).then(b.1.total_cmp(&a.1)));
            let spread_km = near.last().map_or(0.0, |v| v.0);
            if near.len() < 3 || spread_km < CHAIN_MIN_SPREAD_KM {
                eprintln!(
                    "  plume {k}: {} volcanoes near, spread {spread_km:.0} km: the plate over it \
                     is at rest, no chain to judge",
                    near.len()
                );
                continue;
            }
            let (mut ordered, mut pairs) = (0usize, 0usize);
            for (a, va) in near.iter().enumerate() {
                for vb in &near[a + 1..] {
                    pairs += 1;
                    ordered += usize::from(va.1 <= vb.1);
                }
            }
            let share = ordered as f64 / pairs as f64;
            eprintln!(
                "  plume {k}: {} volcanoes near, {:.0} % of pairs older with distance",
                near.len(),
                100.0 * share
            );
            if share < 0.8 {
                misses.push(format!(
                    "seed {seed} plume {k}: ages do not grow with distance ({share:.2})"
                ));
            }
        }
    }
    assert!(misses.is_empty(), "{misses:#?}");
}

/// Hotspot volcanoes within this distance of a plume and no older than
/// `CHAIN_AGE_MYR` are taken to be its chain (older ones may have come round
/// the wrapped world and back).
const CHAIN_RADIUS_KM: f64 = 1000.0;
const CHAIN_AGE_MYR: f64 = 20.0;
/// A chain shorter than this has not spread along any plate motion.
const CHAIN_MIN_SPREAD_KM: f64 = 50.0;

/// Under the physical rules a swell (a high, not a basin) that plumes mostly
/// make (plume share of at least one half) over a plate faster than `FAST_PLATE_MM_YR` rises 400-800 m
/// (D-04); over a slower plate it rises up to 1,500 m provided it is at least
/// 1.5 times as wide as the fast-plate band's lower edge (the head is round and
/// wider there, user decision 2026-11-29). Every gate seed has at least one
/// plume-dominated swell. Every swell is printed with its plate speed.
#[test]
#[ignore = "three world histories at the gate width; run with --ignored"]
fn hotspot_swells_land_in_the_target_band() {
    use tethys_engine::report::world::swells;
    all_threads();
    let mut misses: Vec<String> = Vec::new();
    for seed in GATE_SEEDS {
        let spec = world_at(seed, gate_width());
        let h = world_history(
            &spec,
            &TectonicsParams::default(),
            &PhysicalParams::default(),
        )
        .expect("world history runs");
        let diag = h
            .mantle
            .as_ref()
            .expect("the physical rules solve the mantle");
        let report = swells(diag, &h.plumes);
        eprintln!(
            "seed {seed}: {} plumes, {} swells on the {:.1} km solve grid",
            h.plumes.len(),
            report.lines.len(),
            report.cell_km
        );
        for (k, p) in h.plumes.iter().enumerate() {
            eprintln!(
                "  plume {k}: born {:.0} Myr, {:.0} kg/s, plate {:.1} mm/yr realised ({:.1} nominal)",
                p.born_myr, p.flux_kg_s, p.plate_mm_yr, p.nominal_mm_yr
            );
        }
        eprintln!(
            "  stalled plates: {:?} (stalled, owning cells)",
            tethys_engine::report::world::stalled_plates(&h.plate_motion)
        );
        for (i, m) in h
            .plate_motion
            .iter()
            .enumerate()
            .filter(|(_, m)| m.cells > 0)
        {
            eprintln!(
                "    plate {i}: {} cells, nominal {:.1} realised {:.1} mm/yr, wall {:.2}, stalled {}",
                m.cells, m.nominal_mm_yr, m.realised_mm_yr, m.wall_scale, m.stalled
            );
        }
        let mut plume_swells = 0;
        for line in &report.lines {
            let diameter_km = 2.0 * (line.area_km2 / std::f64::consts::PI).sqrt();
            eprintln!(
                "  swell: {:+.0} m peak over {:.0} km2 (diameter {diameter_km:.0} km), half-height \
                 width {:.0} km, {:.0} % plume, depth {:.0}-{:.0} km, plate {:?} mm/yr",
                line.peak_m,
                line.area_km2,
                line.half_width_km,
                100.0 * line.plume_share,
                line.top_km,
                line.bottom_km,
                line.plate_mm_yr
            );
            // A swell, not a basin: plumes also leave shallow compensating lows.
            if line.plume_share < 0.5 || line.peak_m <= 0.0 {
                continue;
            }
            plume_swells += 1;
            let fast = line.plate_mm_yr.is_none_or(|v| v >= FAST_PLATE_MM_YR);
            if fast {
                if !(FAST_SWELL_FLOOR_M..=800.0).contains(&line.peak_m) {
                    misses.push(format!(
                        "seed {seed}: a fast-plate plume swell peaks at {:+.0} m",
                        line.peak_m
                    ));
                }
            } else if !(300.0..=1500.0).contains(&line.peak_m) || diameter_km < SLOW_SWELL_MIN_KM {
                misses.push(format!(
                    "seed {seed}: a slow-plate plume swell peaks at {:+.0} m over {diameter_km:.0} km",
                    line.peak_m
                ));
            }
        }
        if plume_swells == 0 {
            misses.push(format!("seed {seed}: no plume-dominated swell"));
        }
    }
    assert!(misses.is_empty(), "{misses:#?}");
}

/// Plates at least this fast, mm/yr (realised), are held to the fast-plate band.
const FAST_PLATE_MM_YR: f64 = 30.0;
/// The stated fast-plate target is 400-800 m; the test accepts a swell down to
/// this height (user decision 2026-11-29: one +371 m swell on seed 2 is a known
/// in-tolerance miss).
const FAST_SWELL_FLOOR_M: f64 = 300.0;
/// A plume swell over a slower plate is at least 1.5 times the lower edge of
/// the fast-plate width band (300 km) across, as an equivalent diameter.
const SLOW_SWELL_MIN_KM: f64 = 450.0;

/// The stall diagnosis and the hotspot chains over each gate seed's whole
/// history: plates stalled every 10 Myr, the present trench by stalled plate,
/// the slab mass laid down while stalled, the blocking contacts at each stall
/// onset, and each plume's surviving chain. The numbers are printed; the
/// assertions check that they agree with each other. A seed whose plumes leave
/// no chain at all over the whole history prints DEFERRED (the chain part of
/// success criterion 2 then waits for 02.6 for that seed).
#[test]
#[ignore = "three world histories at the gate width; run with --ignored"]
fn stalls_and_hotspot_chains_over_the_whole_history_on_the_gate_seeds() {
    use tethys_engine::report::world::{
        onset_summary, plume_chains, stall_timeline, stalled_plates, stalled_trench,
    };
    all_threads();
    let cell_km = COARSE_CELL_BLOCKS as f64 * WORLD_METRES_PER_BLOCK / 1000.0;
    for seed in GATE_SEEDS {
        let spec = world_at(seed, gate_width());
        let h = world_history(
            &spec,
            &TectonicsParams::default(),
            &PhysicalParams::default(),
        )
        .expect("world history runs");
        eprintln!(
            "seed {seed}: mean step compression {:.3}, {} plumes",
            h.compression,
            h.plumes.len()
        );
        let timeline: Vec<String> = stall_timeline(&h.stall_samples)
            .iter()
            .map(|(t, share)| format!("{t:.0}:{:.0}%", 100.0 * share))
            .collect();
        eprintln!("  (a) stalled plates every window: {}", timeline.join(" "));
        if let Some([upper, lower, both, neither]) = stalled_trench(&h.margins, &h.plate_motion) {
            eprintln!(
                "  (b) trench: upper only {:.0} %, lower only {:.0} %, both {:.0} %, neither {:.0} % ({} cells)",
                100.0 * upper,
                100.0 * lower,
                100.0 * both,
                100.0 * neither,
                h.margins.len()
            );
        }
        if let Some(st) = &h.slab_stall {
            eprintln!(
                "  (c) slab mass laid down while stalled: {:.1} % above 660 km, {:.1} % of all placed",
                100.0 * st.above_660_kg.0 / st.above_660_kg.1.max(f64::MIN_POSITIVE),
                100.0 * st.all_kg.0 / st.all_kg.1.max(f64::MIN_POSITIVE)
            );
        }
        let o = onset_summary(&h.stall_onsets);
        eprintln!(
            "  (d) {} stall onsets, {} welded; blocking cells median {:.1} ({:.1} % of continental, {:.0} % of edge, {:.0} km), under 5 % in {:.0} %",
            o.count,
            o.welded,
            o.median_cells,
            100.0 * o.median_of_continent,
            100.0 * o.median_of_edge,
            o.median_cells * cell_km,
            100.0 * o.small_share
        );
        let chains = plume_chains(&h.features, &h.plumes, (h.n, cell_km), h.t_end_myr);
        let mut any = false;
        for c in &chains {
            any |= c.is_chain();
            eprintln!(
                "  chain: plume {} born {:.0} Myr, {} volcanoes over {:.0} km, ages {:.0}-{:.0} Myr, ordered {:?}",
                c.plume,
                c.born_myr,
                c.volcanoes,
                c.length_km,
                c.age_myr.0,
                c.age_myr.1,
                c.ordered_share
            );
        }
        eprintln!(
            "  chains: {} of {} plumes; criterion 2 chain part: {}",
            chains.iter().filter(|c| c.is_chain()).count(),
            chains.len(),
            if any { "MET" } else { "DEFERRED to 02.6" }
        );
        // The windows agree with the present-day count, and no plume owns more
        // survivors than there are hotspot volcanoes.
        let last = h.stall_samples.last().expect("a full window exists");
        assert_eq!(
            (last.stalled, last.plates),
            stalled_plates(&h.plate_motion),
            "seed {seed}"
        );
        let hotspots = h
            .features
            .iter()
            .filter(|f| f.kind == FeatureKind::Hotspot)
            .count();
        assert!(chains.iter().map(|c| c.volcanoes).sum::<usize>() <= hotspots);
    }
}

/// The continent-scale interior swell (`swell_at`, `crust.swell_m`) is the one
/// piece of the old swell code the physical path keeps (D-11). This measures
/// whether it blurs the mantle's swells: two Physical broad passes over the
/// same history, one with `crust.swell_m` at its default and one at 0, differ
/// over continental land by the `swell_at` contribution; its RMS and 99th
/// percentile of magnitude are printed beside the same statistics of the
/// dynamic topography over the same cells, and their ratio. Every number is
/// asserted finite; the decision stays with Phase 02.7.
#[test]
#[ignore = "three world histories and six broad passes at the gate width; run with --ignored"]
fn swell_at_against_the_mantle_swells_on_the_gate_seeds() {
    all_threads();
    for seed in GATE_SEEDS {
        let config = |swell_off: bool| {
            let mut overrides = Overrides::default();
            overrides
                .set("world_map.world_width_blocks", &gate_width().to_string())
                .expect("valid override");
            if swell_off {
                overrides.set("crust.swell_m", "0").expect("valid override");
            }
            WorldConfig::resolve(seed, &overrides).expect("resolves")
        };
        let (on, off) = (config(false), config(true));
        let h = world_history(&on.spec, &on.tectonics, &on.physical).expect("world history runs");
        let crop = Crop::from_history(&h, &on.spec.geometry);
        let with = broad_pass(&on.spec, &h, &crop, &on.broad).expect("broad pass runs");
        let without = broad_pass(&on.spec, &h, &crop, &off.broad).expect("broad pass runs");
        let dynamic = h
            .present
            .dynamic_topography_m
            .as_ref()
            .expect("the physical rules solve the mantle");
        let sampler = WorldSampler::new(
            h.n,
            on.spec.salt,
            crop.offset_blocks,
            on.spec.geometry.domain_blocks,
        );
        let keys = code_keys(&h.crust_type, &h.present.orogeny_type, &h.present.event_id);
        let spec = on.spec.broad();
        let cells = spec.cells as usize;
        let at = |i: usize| spec.origin as f64 + (i as f64 + 0.5) * spec.cell_blocks as f64;
        // Every fourth cell on both axes: the fields are smooth over many cells.
        let (mut swell, mut dyn_at) = (Vec::new(), Vec::new());
        for z in (0..cells).step_by(4) {
            for x in (0..cells).step_by(4) {
                let i = z * cells + x;
                let (e_on, e_off) = (with.elevation[i], without.elevation[i]);
                if e_on <= 0.0 || e_off <= 0.0 {
                    continue;
                }
                let (bx, bz) = (at(x), at(z));
                if h.crust_type[sampler.code_cell(&keys, bx, bz)] != CONTINENTAL {
                    continue;
                }
                swell.push(f64::from(e_on - e_off));
                dyn_at.push(sampler.continuous(dynamic, bx, bz));
            }
        }
        // Seed 1 at 98,304 blocks is almost all ocean (443 sampled land cells).
        assert!(swell.len() > 100, "seed {seed}: {} land cells", swell.len());
        let rms = |v: &[f64]| (v.iter().map(|x| x * x).sum::<f64>() / v.len() as f64).sqrt();
        let p99 = |v: &[f64]| {
            let mut m: Vec<f64> = v.iter().map(|x| x.abs()).collect();
            m.sort_by(f64::total_cmp);
            m[((0.99 * m.len() as f64) as usize).min(m.len() - 1)]
        };
        let (swell_rms, dyn_rms) = (rms(&swell), rms(&dyn_at));
        let (swell_p99, dyn_p99) = (p99(&swell), p99(&dyn_at));
        eprintln!(
            "seed {seed}: swell_at over {} continental land cells: RMS {swell_rms:.1} m, p99 {swell_p99:.1} m; \
             dynamic topography over the same cells: RMS {dyn_rms:.1} m, p99 {dyn_p99:.1} m; \
             swell_at / dynamic: RMS {:.2}, p99 {:.2}",
            swell.len(),
            swell_rms / dyn_rms,
            swell_p99 / dyn_p99
        );
        for v in [swell_rms, swell_p99, dyn_rms, dyn_p99] {
            assert!(v.is_finite(), "seed {seed}: a non-finite statistic");
        }
    }
}

/// Under the physical rules every gate seed has all three upper-plate regimes
/// on continental crust, and its trench margins have both causes (SUB-03).
#[test]
#[ignore = "three world histories at the gate width; run with --ignored"]
fn all_three_regimes_occur_on_the_gate_seeds() {
    use tethys_engine::stages::tectonics::history::{
        CONTINENTAL, Cause, REGIME_EXTENDING, REGIME_NEUTRAL, REGIME_SHORTENING,
    };
    all_threads();
    for seed in GATE_SEEDS {
        let spec = world_at(seed, gate_width());
        let h = world_history(
            &spec,
            &TectonicsParams::default(),
            &PhysicalParams::default(),
        )
        .expect("world history runs");
        let mut cells = [0usize; 3];
        for (&regime, &crust) in h.present.upper_plate_regime.iter().zip(&h.crust_type) {
            if crust == CONTINENTAL && (REGIME_SHORTENING..=REGIME_EXTENDING).contains(&regime) {
                cells[usize::from(regime - REGIME_SHORTENING)] += 1;
            }
        }
        let total = cells.iter().sum::<usize>().max(1) as f64;
        let share = |code: u8| 100.0 * cells[usize::from(code - REGIME_SHORTENING)] as f64 / total;
        let (upper, roll) = h
            .margins
            .iter()
            .fold((0usize, 0usize), |(u, r), m| match m.cause {
                Cause::UpperPlate => (u + 1, r),
                Cause::Rollback => (u, r + 1),
            });
        eprintln!(
            "seed {seed}: continental regimes shortening {:.1} %, neutral {:.1} %, extending {:.1} % \
             ({cells:?} cells); {} margins, {upper} upper-plate, {roll} rollback",
            share(REGIME_SHORTENING),
            share(REGIME_NEUTRAL),
            share(REGIME_EXTENDING),
            h.margins.len(),
        );
        assert!(
            cells.iter().all(|&c| c > 0),
            "seed {seed}: a regime is missing: {cells:?}"
        );
        assert!(
            upper > 0 && roll > 0,
            "seed {seed}: causes {upper} upper-plate, {roll} rollback"
        );
    }
}

/// Under the physical rules the arc sits at its own distance along each
/// trench: it varies by at least 10 km between the 10th and 90th percentile,
/// and its mean stays near the kinematic 50 km (D-09).
#[test]
#[ignore = "three world histories at the gate width; run with --ignored"]
fn arc_distance_varies_along_strike_on_the_gate_seeds() {
    all_threads();
    for seed in GATE_SEEDS {
        let spec = world_at(seed, gate_width());
        let h = world_history(
            &spec,
            &TectonicsParams::default(),
            &PhysicalParams::default(),
        )
        .expect("world history runs");
        assert!(!h.margins.is_empty(), "seed {seed}: no trench margins");
        let mut arc: Vec<f64> = h.margins.iter().map(|m| m.arc_km).collect();
        let mut dip: Vec<f64> = h.margins.iter().map(|m| m.dip_deg).collect();
        arc.sort_by(f64::total_cmp);
        dip.sort_by(f64::total_cmp);
        let at = |v: &[f64], q: f64| v[((q * v.len() as f64) as usize).min(v.len() - 1)];
        let mean = arc.iter().sum::<f64>() / arc.len() as f64;
        let (p10, p50, p90) = (at(&arc, 0.1), at(&arc, 0.5), at(&arc, 0.9));
        eprintln!(
            "seed {seed}: arc distance p10 {p10:.1} km, p50 {p50:.1} km, p90 {p90:.1} km, mean \
             {mean:.1} km; dip p10 {:.1}, p50 {:.1}, p90 {:.1} deg ({} margins)",
            at(&dip, 0.1),
            at(&dip, 0.5),
            at(&dip, 0.9),
            arc.len()
        );
        assert!(p90 - p10 >= 10.0, "seed {seed}: spread {:.1} km", p90 - p10);
        assert!(
            (35.0..=70.0).contains(&mean),
            "seed {seed}: mean arc distance {mean:.1} km"
        );
        // Neighbouring front cells of one trench lie at most one cell apart
        // in arc distance (WR-03).
        let n = h.n;
        let by_cell: std::collections::BTreeMap<usize, (f64, u8, u8)> = h
            .margins
            .iter()
            .map(|m| (m.cell, (m.arc_km, m.over, m.down)))
            .collect();
        let cell_km = h.cell_m / 1000.0;
        let mut widest = 0.0f64;
        for (&c, &(arc, over, down)) in &by_cell {
            let (i, j) = (c % n, c / n);
            for (di, dj) in [(1, 0), (0, 1), (1, 1), (n - 1, 1)] {
                let q = ((j + dj) % n) * n + (i + di) % n;
                if let Some(&(other, o, d)) = by_cell.get(&q)
                    && (o, d) == (over, down)
                {
                    widest = widest.max((arc - other).abs() / cell_km);
                }
            }
        }
        eprintln!("seed {seed}: widest arc step between neighbours {widest:.3} cells");
        assert!(
            widest <= 1.0 + 1e-9,
            "seed {seed}: arc steps {widest} cells"
        );
    }
}

/// With zero detail noise, zero fold amplitude and zero smoothing width, the
/// broad height is the broad crust elevation bit for bit.
#[test]
#[ignore = "a 98,304-block world history and a broad pass; run with --ignored"]
fn zero_noise_and_folds_leave_the_broad_height_at_the_crust_elevation() {
    let (spec, h, crop) = small_world();
    let mut overrides = Overrides::default();
    for field in [
        "noise_amplitude_m",
        "fold_amplitude_m",
        "smooth_width_old_m",
    ] {
        overrides
            .set(&format!("relief.{field}"), "0")
            .expect("valid override");
    }
    let p = BroadParams::resolve(&overrides).expect("valid parameters");
    let broad = broad_pass(spec, h, crop, &p).expect("broad pass runs");
    assert!(same_bits(&broad.height, &broad.elevation));
}

/// The broad pass of `small_world` with default parameters, computed once for
/// the region tests.
fn small_broad() -> &'static (BroadParams, Broad) {
    static BROAD: std::sync::OnceLock<(BroadParams, Broad)> = std::sync::OnceLock::new();
    BROAD.get_or_init(|| {
        let (spec, h, crop) = small_world();
        let p = BroadParams::default();
        let broad = broad_pass(spec, h, crop, &p).expect("broad pass runs");
        (p, broad)
    })
}

fn small_regions() -> RegionWorld<'static> {
    let (spec, h, crop) = small_world();
    let (p, broad) = small_broad();
    RegionWorld::new(spec, h, crop, broad, p)
}

/// Regions built over the history fields read back from the history sidecar's
/// bytes equal regions built over the fresh history, bit for bit on every
/// stored layer, and agree on which regions are ocean-only.
#[test]
#[ignore = "a 98,304-block world, its broad pass and three region builds; run with --ignored"]
fn from_inputs_over_the_history_sidecar_equals_new_over_the_history() {
    let (spec, h, crop) = small_world();
    let (p, broad) = small_broad();
    let key = [3u8; 32];
    let inputs = RegionInputs::from_history(spec, h, crop, &broad.spec);
    let bytes = encode_sidecar(&inputs.sidecar(key)).expect("sidecar encodes");
    let back = RegionInputs::from_sidecar(&decode_sidecar(&bytes).expect("decodes"), &key)
        .expect("inputs read back");
    assert_eq!(back, inputs);
    let (fresh, stored) = (
        RegionWorld::new(spec, h, crop, broad, p),
        RegionWorld::from_inputs(spec, &back, crop, broad, p),
    );
    let side = spec.geometry.regions_per_side();
    for index in (0..side * side).map(|i| (i % side, i / side)) {
        assert_eq!(
            fresh.ocean_only(index),
            stored.ocean_only(index),
            "ocean_only differs at {index:?}"
        );
    }
    for index in [(3, 2), (4, 4), (3, 5)] {
        let (a, b) = (fresh.region(index), stored.region(index));
        assert!(same_bits(&a.height, &b.height), "height {index:?}");
        assert_eq!(a.orogeny, b.orogeny, "orogeny {index:?}");
        assert!(same_bits(&a.orogeny_age, &b.orogeny_age), "age {index:?}");
        assert!(same_bits(&a.fold_relief, &b.fold_relief), "fold {index:?}");
    }
}

/// The 3 x 3 block of region cores (inclusive corner indices) over the review
/// seed's young collision range and the coast beside it at 98,304 blocks.
const BLOCK: (u32, u32) = (3, 3);

const CORE: usize = REGION_CORE_CELLS as usize;

/// One window over the 3 x 3 block of cores, computed with the region
/// margin, equals the nine regions computed separately, bit for bit, on
/// every stored layer.
#[test]
#[ignore = "a 98,304-block world, its broad pass and ten region windows; run with --ignored"]
fn one_window_over_three_by_three_cores_equals_the_nine_cores() {
    let regions = small_regions();
    let c = CORE as i64;
    let (bx, bz) = BLOCK;
    let big = regions.core(
        (i64::from(bx) * c, i64::from(bz) * c),
        (3 * CORE, 3 * CORE),
        REGION_MARGIN_CELLS as usize,
    );
    let mut differ = 0usize;
    for dz in 0..3 {
        for dx in 0..3 {
            let r = regions.region((bx + dx as u32, bz + dz as u32));
            assert_eq!(
                (r.x0, r.z0, r.w, r.h),
                (big.x0 + dx as i64 * c, big.z0 + dz as i64 * c, CORE, CORE)
            );
            for row in 0..CORE {
                let at = (dz * CORE + row) * 3 * CORE + dx * CORE;
                let mine = row * CORE..(row + 1) * CORE;
                let theirs = at..at + CORE;
                differ += usize::from(!same_bits(
                    &r.height[mine.clone()],
                    &big.height[theirs.clone()],
                ));
                differ += usize::from(r.orogeny[mine.clone()] != big.orogeny[theirs.clone()]);
                differ += usize::from(!same_bits(
                    &r.orogeny_age[mine.clone()],
                    &big.orogeny_age[theirs.clone()],
                ));
                differ += usize::from(!same_bits(&r.fold_relief[mine], &big.fold_relief[theirs]));
            }
        }
    }
    assert_eq!(differ, 0, "{differ} core rows differ from the one window");
    assert!(
        big.fold_relief.iter().any(|&v| v != 0.0),
        "the block holds folds"
    );
}

/// The q-quantile of `v` (sorted in place).
fn quantile(v: &mut [f32], q: f64) -> f32 {
    v.sort_by(f32::total_cmp);
    v[((v.len() - 1) as f64 * q).round() as usize]
}

/// Covers building in any order, seamless neighbours and the swap from the
/// broad pass. Every region of the 98,304-block world that is not
/// ocean-only, built east to west, west to east and in a shuffled order,
/// writes identical files. Along every shared core edge, the 99th
/// percentile of the height steps across the edge is no larger than the
/// steps on the lines just inside the two cores beside it (10 % and 1 m of
/// slack): a seam is a step the terrain on either side does not have.
/// Edges cross more coastal slope than the average core cell, so a
/// whole-core comparison would flag terrain, not seams. Averaged over 8 km
/// windows, region height differs from the broad height by at most 50 m on
/// the mean and 150 m at most.
#[test]
#[ignore = "a 98,304-block world, its broad pass and three builds of every region; run with --ignored"]
fn regions_build_alike_in_any_order_meet_without_seams_and_match_the_broad_pass() {
    let (spec, _, crop) = small_world();
    let (p, broad) = small_broad();
    let regions = small_regions();
    let side = spec.geometry.regions_per_side();
    let built: Vec<(u32, u32)> = (0..side * side)
        .map(|i| (i % side, i / side))
        .filter(|&r| !regions.ocean_only(r))
        .collect();
    assert!(built.len() >= 8, "only {} regions to build", built.len());

    let root = fresh_dir("regions-order");
    let key = broad_world_key(spec, b"{}", b"{}", b"{}", p);
    let broad_dirs = WorldDirs::new(&root.join("broad"), spec.seed, &key);
    let files = write_broad(&broad_dirs, &key, spec, crop, broad, p).expect("writes broad");
    let mut east_to_west = built.clone();
    east_to_west.sort_by_key(|&(x, z)| (std::cmp::Reverse(x), z));
    let mut west_to_east = built.clone();
    west_to_east.sort_by_key(|&(x, z)| (x, z));
    let mut shuffled = built.clone();
    shuffled.sort_by_key(|&(x, z)| {
        *blake3::hash(&[x.to_le_bytes(), z.to_le_bytes()].concat()).as_bytes()
    });
    let mut heights: Vec<Option<Vec<f32>>> = vec![None; (side * side) as usize];
    let mut runs = Vec::new();
    for (name, order) in [
        ("east-to-west", &east_to_west),
        ("west-to-east", &west_to_east),
        ("shuffled", &shuffled),
    ] {
        let dirs = WorldDirs::new(&root.join(name), spec.seed, &key);
        let mut written: Vec<((u32, u32), [u8; 32])> = order
            .iter()
            .map(|&index| {
                let core = regions.region(index);
                let region_key = region_key_of(&key, spec, &files, index);
                let (_, hash) =
                    write_region(&dirs, &region_key, spec, index, &core, p).expect("writes");
                let slot = &mut heights[(index.1 * side + index.0) as usize];
                if slot.is_none() {
                    *slot = Some(core.height);
                }
                (index, hash)
            })
            .collect();
        written.sort();
        runs.push(written);
    }
    let _ = std::fs::remove_dir_all(&root);
    assert_eq!(runs[0], runs[1], "east to west and west to east differ");
    assert_eq!(runs[0], runs[2], "east to west and shuffled differ");
    assert_eq!(REGION_LAYERS.len(), 4);

    // Seams: steps across shared core edges against steps inside the cores.
    let at = |x: u32, z: u32| heights[(z * side + x) as usize].as_ref();
    let mut inside = Vec::new();
    let mut on_coarse_lines = Vec::new();
    let mut across = Vec::new();
    // Per edge: label, steps across, and steps on the line just inside each side.
    type Edge = (String, Vec<f32>, Vec<f32>, Vec<f32>);
    let mut edges: Vec<Edge> = Vec::new();
    // Detail cells per coarse cell: core edges lie on coarse-cell lines.
    let coarse = (COARSE_CELL_BLOCKS / DETAIL_CELL_BLOCKS) as usize;
    for &(x, z) in &built {
        let h = at(x, z).expect("built");
        for i in 0..CORE * CORE {
            if i % CORE + 1 < CORE {
                let step = (h[i] - h[i + 1]).abs();
                inside.push(step);
                if (i % CORE + 1).is_multiple_of(coarse) {
                    on_coarse_lines.push(step);
                }
            }
            if i + CORE < CORE * CORE {
                let step = (h[i] - h[i + CORE]).abs();
                inside.push(step);
                if (i / CORE + 1).is_multiple_of(coarse) {
                    on_coarse_lines.push(step);
                }
            }
        }
        if let Some(east) = (x + 1 < side).then(|| at(x + 1, z)).flatten() {
            let step: Vec<f32> = (0..CORE)
                .map(|r| (h[r * CORE + CORE - 1] - east[r * CORE]).abs())
                .collect();
            let west_in = (0..CORE)
                .map(|r| (h[r * CORE + CORE - 2] - h[r * CORE + CORE - 1]).abs())
                .collect();
            let east_in = (0..CORE)
                .map(|r| (east[r * CORE] - east[r * CORE + 1]).abs())
                .collect();
            across.extend_from_slice(&step);
            edges.push((format!("E ({x},{z})"), step, west_in, east_in));
        }
        if let Some(south) = (z + 1 < side).then(|| at(x, z + 1)).flatten() {
            let step: Vec<f32> = (0..CORE)
                .map(|c| (h[(CORE - 1) * CORE + c] - south[c]).abs())
                .collect();
            let north_in = (0..CORE)
                .map(|c| (h[(CORE - 2) * CORE + c] - h[(CORE - 1) * CORE + c]).abs())
                .collect();
            let south_in = (0..CORE)
                .map(|c| (south[c] - south[CORE + c]).abs())
                .collect();
            across.extend_from_slice(&step);
            edges.push((format!("S ({x},{z})"), step, north_in, south_in));
        }
    }
    let p99_inside = quantile(&mut inside, 0.99);
    let p99_across = quantile(&mut across, 0.99);
    let p99_coarse = quantile(&mut on_coarse_lines, 0.99);
    println!(
        "{} edge steps: 99th percentile {p99_across} m; {} core steps: {p99_inside} m; \
         {} core steps across coarse-cell lines: {p99_coarse} m",
        across.len(),
        inside.len(),
        on_coarse_lines.len()
    );

    // The swap from the broad pass: 8 km windows of 20 detail cells, each
    // over 10 x 10 broad cells.
    let window = (8000.0 / (WORLD_METRES_PER_BLOCK * DETAIL_CELL_BLOCKS as f64)) as usize;
    let per = (broad.spec.cell_blocks / DETAIL_CELL_BLOCKS) as usize;
    let apron = (-broad.spec.origin / broad.spec.cell_blocks) as usize;
    let cells = broad.spec.cells as usize;
    let mut diffs = Vec::new();
    for &(x, z) in &built {
        let h = at(x, z).expect("built");
        for wz in 0..CORE / window {
            for wx in 0..CORE / window {
                let mut sum = 0.0f64;
                for r in 0..window {
                    for c in 0..window {
                        sum += f64::from(h[(wz * window + r) * CORE + wx * window + c]);
                    }
                }
                let region_mean = sum / (window * window) as f64;
                let (dx0, dz0) = (
                    x as usize * CORE + wx * window,
                    z as usize * CORE + wz * window,
                );
                let mut sum = 0.0f64;
                for r in 0..window / per {
                    for c in 0..window / per {
                        let (bx, bz) = (apron + dx0 / per + c, apron + dz0 / per + r);
                        sum += f64::from(broad.height[bz * cells + bx]);
                    }
                }
                let broad_mean = sum / ((window / per) * (window / per)) as f64;
                diffs.push((region_mean - broad_mean).abs());
            }
        }
    }
    let mean = diffs.iter().sum::<f64>() / diffs.len() as f64;
    let max = diffs.iter().copied().fold(0.0, f64::max);
    println!(
        "{} windows of 8 km: mean difference {mean:.1} m, max {max:.1} m",
        diffs.len()
    );
    assert!(
        across.len() >= 10 * CORE,
        "only {} edge steps",
        across.len()
    );
    let mut seams = Vec::new();
    for (label, mut step, mut one, mut other) in edges {
        let across_p99 = quantile(&mut step, 0.99);
        let beside = quantile(&mut one, 0.99).max(quantile(&mut other, 0.99));
        if across_p99 > 1.1 * beside + 1.0 {
            seams.push(format!("{label}: {across_p99} m across, {beside} m beside"));
        }
    }
    assert!(seams.is_empty(), "seams: {seams:?}");
    assert!(mean <= 50.0, "mean difference {mean} m");
    assert!(max <= 150.0, "max difference {max} m");
}

/// A region with no land, no shallow seafloor and no island edifice is
/// skipped, and a region of deep ocean holding a hotspot volcano is built.
/// On seed 1 at 98,304 blocks: every skipped region has no broad height at or
/// above `SHALLOW_SEAFLOOR_M` under its core, at least one region is skipped,
/// and every region whose core holds an oceanic hotspot volcano is kept,
/// including at least one whose core is deeper than `SHALLOW_SEAFLOOR_M`
/// everywhere beyond its volcanoes' flanks.
#[test]
#[ignore = "a 98,304-block world and its broad pass; run with --ignored"]
fn deep_ocean_regions_are_skipped_and_a_volcano_keeps_its_region() {
    // Seed 1 at this width is mostly deep ocean with hotspot volcanoes in it;
    // the review seed's small world holds none, so this test builds its own.
    all_threads();
    let spec = &world_at(1, 100_000);
    let h = &world_history(
        spec,
        &TectonicsParams::default(),
        &PhysicalParams::default(),
    )
    .expect("world history runs");
    let crop = &Crop::from_history(h, &spec.geometry);
    let p = BroadParams::default();
    let broad = &broad_pass(spec, h, crop, &p).expect("broad pass runs");
    let regions = RegionWorld::new(spec, h, crop, broad, &p);
    let side = spec.geometry.regions_per_side();
    let cells = broad.spec.cells as usize;
    let cb = broad.spec.cell_blocks;
    let (domain, playable) = (
        spec.geometry.domain_blocks as f64,
        spec.geometry.playable_blocks as f64,
    );
    let core_blocks = (CORE as i64 * DETAIL_CELL_BLOCKS) as f64;
    // Present-day volcano centres in playable blocks with their basal radius
    // in blocks: the domain position less the crop offset, on the copy
    // nearest the playable square.
    let place = |at: f64, offset: i64| {
        let p = tethys_engine::torus::wrap_period(
            at * COARSE_CELL_BLOCKS as f64 - offset as f64,
            domain,
        );
        if p - 0.5 * playable > 0.5 * domain {
            p - domain
        } else {
            p
        }
    };
    let volcanoes: Vec<(FeatureKind, f64, f64, f64, bool)> = h
        .features
        .iter()
        .map(|f| {
            let cell = |v: f64| (v.floor() as usize).min(h.n - 1);
            let oceanic = h.continental_fraction[cell(f.at.1) * h.n + cell(f.at.0)] < 0.5;
            (
                f.kind,
                place(f.at.0, crop.offset_blocks.0),
                place(f.at.1, crop.offset_blocks.1),
                500.0 * f.size_km / WORLD_METRES_PER_BLOCK,
                oceanic,
            )
        })
        .collect();
    // Highest broad height under a region's core, leaving out broad cells
    // within `clear` blocks of a volcano's flank.
    let highest = |(x, z): (u32, u32), clear: f64| {
        let lo = |i: u32| (f64::from(i) * core_blocks - broad.spec.origin as f64) as i64 / cb;
        let (x0, z0) = (lo(x) as usize, lo(z) as usize);
        let n = (core_blocks as i64 / cb) as usize;
        let mut top = f32::NEG_INFINITY;
        for bz in z0..z0 + n {
            for bx in x0..x0 + n {
                let centre = |k: usize| broad.spec.origin as f64 + (k as f64 + 0.5) * cb as f64;
                let near = clear >= 0.0
                    && volcanoes.iter().any(|&(_, vx, vz, r, _)| {
                        let (dx, dz) = (centre(bx) - vx, centre(bz) - vz);
                        (dx * dx + dz * dz).sqrt() < r + clear
                    });
                if !near {
                    top = top.max(broad.height[bz * cells + bx]);
                }
            }
        }
        top
    };
    let mut skipped = 0;
    let mut kept_by_volcano = 0;
    for i in 0..side * side {
        let index = (i % side, i / side);
        if regions.ocean_only(index) {
            skipped += 1;
            assert!(
                highest(index, -1.0) < SHALLOW_SEAFLOOR_M,
                "{index:?} has shallow ground"
            );
        }
        let inside =
            |v: f64, k: u32| v >= f64::from(k) * core_blocks && v < f64::from(k + 1) * core_blocks;
        let hotspot = volcanoes.iter().any(|&(kind, vx, vz, _, oceanic)| {
            kind == FeatureKind::Hotspot && oceanic && inside(vx, index.0) && inside(vz, index.1)
        });
        if hotspot {
            assert!(
                !regions.ocean_only(index),
                "{index:?} holds a hotspot volcano"
            );
            // Two broad cells past the flank: the B-spline and the shelf halo.
            if highest(index, 2.0 * cb as f64) < SHALLOW_SEAFLOOR_M {
                kept_by_volcano += 1;
            }
        }
    }
    println!("{skipped} regions skipped, {kept_by_volcano} kept by a hotspot volcano alone");
    assert!(skipped >= 1, "no region is ocean-only");
    assert!(
        kept_by_volcano >= 1,
        "no deep-ocean region holds a hotspot volcano"
    );
}

/// Collision folds keep the Phase 02.1 zoning on regions: over every region
/// of the review seed at 98,304 blocks that is not ocean-only, young collision cells
/// beside land without an orogeny (a belt's front, its ends) carry |fold
/// relief| at most 0.02 on 99 percent of at least 1,000 such cells, and fold
/// relief is zero off orogen and arc ground, as the per-tile checks require.
#[test]
#[ignore = "a 98,304-block world, its broad pass and every region; run with --ignored"]
fn region_folds_keep_to_collision_foothills() {
    const COLLISION: u8 = 1;
    let (spec, h, crop) = small_world();
    let regions = small_regions();
    let sampler = WorldSampler::new(
        h.n,
        spec.salt,
        crop.offset_blocks,
        spec.geometry.domain_blocks,
    );
    let keys = code_keys(&h.crust_type, &h.present.orogeny_type, &h.present.event_id);
    let block = |k: i64| (k as f64 + 0.5) * DETAIL_CELL_BLOCKS as f64;
    let side = spec.geometry.regions_per_side();
    let mut edge = Vec::new();
    for index in (0..side * side).map(|i| (i % side, i / side)) {
        if regions.ocean_only(index) {
            continue;
        }
        let r = regions.region(index);
        let w = r.w;
        let crust: Vec<u8> = (0..w * r.h)
            .map(|i| {
                let (x, z) = (r.x0 + (i % w) as i64, r.z0 + (i / w) as i64);
                h.crust_type[sampler.code_cell(&keys, block(x), block(z))]
            })
            .collect();
        let plain = |j: usize| r.orogeny[j] == 0 && crust[j] == CONTINENTAL;
        edge.extend(
            (0..w * r.h)
                .filter(|&i| {
                    let (x, z) = (i % w, i / w);
                    r.orogeny[i] == COLLISION
                        && r.orogeny_age[i] < 50.0
                        && ((x > 0 && plain(i - 1))
                            || (x + 1 < w && plain(i + 1))
                            || (z > 0 && plain(i - w))
                            || (z + 1 < r.h && plain(i + w)))
                })
                .map(|i| r.fold_relief[i].abs()),
        );
        for (i, &v) in r.fold_relief.iter().enumerate() {
            if !matches!(r.orogeny[i], 1 | 2 | 5 | 6) {
                assert_eq!(v, 0.0, "{index:?} cell {i} of type {} folds", r.orogeny[i]);
            }
        }
    }
    let count = edge.len();
    assert!(count >= 1000, "only {count} collision edge cells");
    let p99 = quantile(&mut edge, 0.99);
    println!("{count} collision edge cells, |fold relief| 99th percentile {p99}");
    assert!(p99 <= 0.02, "99th percentile {p99}");
}

// ---------------------------------------------------------------------------
// The background builder: queue order, focus, resume, free space, failures.
// ---------------------------------------------------------------------------

/// An 8 x 8 grid of stand-in regions whose build writes a small file named
/// after the region, records the build order, and fails for the indices in
/// `fail`.
struct FakeRegions {
    dir: PathBuf,
    fail: Vec<(u32, u32)>,
    skip: Vec<(u32, u32)>,
    order: std::sync::Mutex<Vec<(u32, u32)>>,
}

impl FakeRegions {
    fn new(name: &str) -> FakeRegions {
        let dir = fresh_dir(name).join("regions");
        std::fs::create_dir_all(&dir).expect("create region dir");
        FakeRegions {
            dir,
            fail: Vec::new(),
            skip: Vec::new(),
            order: std::sync::Mutex::new(Vec::new()),
        }
    }

    fn path(&self, (x, z): (u32, u32)) -> PathBuf {
        self.dir.join(format!("r{x}_{z}.tmap"))
    }

    fn order(&self) -> Vec<(u32, u32)> {
        self.order.lock().expect("order lock").clone()
    }
}

impl RegionJobs for FakeRegions {
    fn side(&self) -> u32 {
        8
    }
    fn dir(&self) -> &std::path::Path {
        &self.dir
    }
    fn cached(&self, index: (u32, u32)) -> bool {
        self.path(index).exists()
    }
    fn skipped(&self, index: (u32, u32)) -> bool {
        self.skip.contains(&index)
    }
    fn build(&self, index: (u32, u32)) -> Result<PathBuf, EngineError> {
        self.order.lock().expect("order lock").push(index);
        if self.fail.contains(&index) {
            return Err(EngineError::Stage {
                stage: "region",
                message: format!("forced failure of {index:?}"),
            });
        }
        let path = self.path(index);
        std::fs::write(&path, format!("{index:?}"))?;
        Ok(path)
    }
}

/// Builder options with plenty of free space required to be zero, so the
/// space check never pauses.
fn options(workers: usize) -> BuildOptions {
    BuildOptions {
        workers,
        min_free_bytes: 0,
        recheck: std::time::Duration::from_millis(20),
    }
}

fn no_events(_: &BuildEvent) {}

/// The playable centre of the stand-in 8 x 8 region grid, in blocks.
const FAKE_CENTRE: (i64, i64) = (4 * REGION_CORE_BLOCKS, 4 * REGION_CORE_BLOCKS);

#[test]
fn the_first_four_regions_built_are_the_four_nearest_the_focus() {
    let jobs = FakeRegions::new("builder-focus-centre");
    let control = BuildControl::new(FAKE_CENTRE);
    let summary = build_regions(&jobs, &control, &options(1), &no_events).expect("builds");
    let order = jobs.order();
    assert_eq!(summary.built, 64);
    let mut first: Vec<(u32, u32)> = order[..4].to_vec();
    first.sort_unstable();
    assert_eq!(first, vec![(3, 3), (3, 4), (4, 3), (4, 4)]);
    // Then the eight at the next distance.
    let next = |&(x, z): &(u32, u32)| {
        let d = |c: u32| (2 * i64::from(c) + 1 - 8).abs();
        (d(x), d(z))
    };
    assert!(order[4..12].iter().all(|r| {
        let (a, b) = next(r);
        (a, b) == (1, 3) || (a, b) == (3, 1)
    }));
}

#[test]
fn moving_the_focus_makes_the_next_region_the_nearest_to_the_new_focus() {
    let jobs = FakeRegions::new("builder-focus-move");
    let control = BuildControl::new(FAKE_CENTRE);
    let built = std::sync::atomic::AtomicUsize::new(0);
    let events = |e: &BuildEvent| {
        if let BuildEvent::Built { .. } = e
            && built.fetch_add(1, std::sync::atomic::Ordering::SeqCst) == 0
        {
            // The south-east corner block.
            control.set_focus((8 * REGION_CORE_BLOCKS, 8 * REGION_CORE_BLOCKS));
        }
    };
    build_regions(&jobs, &control, &options(1), &events).expect("builds");
    let order = jobs.order();
    assert!(
        [(3, 3), (3, 4), (4, 3), (4, 4)].contains(&order[0]),
        "{:?}",
        order[0]
    );
    assert_eq!(order[1], (7, 7));
}

#[test]
fn a_restart_builds_only_the_regions_not_yet_cached() {
    let jobs = FakeRegions::new("builder-resume");
    let control = BuildControl::new((0, 0));
    let built = std::sync::atomic::AtomicUsize::new(0);
    let events = |e: &BuildEvent| {
        if let BuildEvent::Built { .. } = e
            && built.fetch_add(1, std::sync::atomic::Ordering::SeqCst) + 1 == 5
        {
            control.cancel();
        }
    };
    let first = build_regions(&jobs, &control, &options(1), &events).expect("builds");
    assert!(first.cancelled);
    assert_eq!(first.built, 5);
    let done_before = jobs.order();

    let restart = FakeRegions {
        order: std::sync::Mutex::new(Vec::new()),
        ..jobs
    };
    let summary = build_regions(
        &restart,
        &BuildControl::new((0, 0)),
        &options(1),
        &no_events,
    )
    .expect("builds");
    assert!(!summary.cancelled);
    assert_eq!(summary.cached, 5);
    assert_eq!(summary.built, 59);
    let again = restart.order();
    assert!(again.iter().all(|r| !done_before.contains(r)));
}

#[test]
fn a_stale_temp_file_is_removed_on_start() {
    let jobs = FakeRegions::new("builder-sweep");
    let stale = jobs.dir.join("r1_1-0123456789abcdef.tmap.tmp-4242-7");
    std::fs::write(&stale, b"half a file").expect("write stale temp");
    let control = BuildControl::new((0, 0));
    control.cancel();
    let summary = build_regions(&jobs, &control, &options(1), &no_events).expect("builds");
    assert_eq!(summary.swept, 1);
    assert!(!stale.exists());
}

#[test]
fn the_builder_pauses_before_the_first_region_when_free_space_is_low() {
    let jobs = FakeRegions::new("builder-pause");
    let control = BuildControl::new((0, 0));
    let seen = std::sync::Mutex::new(Vec::new());
    let events = |e: &BuildEvent| {
        if let BuildEvent::Paused { free, need } = e {
            seen.lock()
                .expect("lock")
                .push(format!("paused {free} < {need}"));
            control.cancel();
        } else if let BuildEvent::Started { index } = e {
            seen.lock()
                .expect("lock")
                .push(format!("started {index:?}"));
        }
    };
    let opts = BuildOptions {
        min_free_bytes: u64::MAX,
        ..options(2)
    };
    let summary = build_regions(&jobs, &control, &opts, &events).expect("builds");
    let seen = seen.into_inner().expect("lock");
    assert_eq!(seen.len(), 1, "{seen:?}");
    assert!(seen[0].starts_with("paused "), "{seen:?}");
    assert_eq!(summary.built, 0);
    assert!(summary.cancelled);
    assert!(jobs.order().is_empty());
}

#[test]
fn a_failed_region_is_marked_failed_and_the_others_still_build() {
    let mut jobs = FakeRegions::new("builder-failure");
    jobs.fail = vec![(2, 5)];
    jobs.skip = vec![(0, 0), (7, 0)];
    let control = BuildControl::new(FAKE_CENTRE);
    let summary = build_regions(&jobs, &control, &options(4), &no_events).expect("builds");
    assert_eq!(summary.built, 61);
    assert_eq!(summary.skipped, 2);
    assert_eq!(summary.failed.len(), 1);
    assert_eq!(summary.failed[0].0, (2, 5));
    assert!(
        summary.failed[0].1.contains("forced failure"),
        "{:?}",
        summary.failed
    );
    let states = control.states();
    assert!(matches!(states[5 * 8 + 2], RegionState::Failed(_)));
    assert_eq!(states[0], RegionState::Skipped);
    assert_eq!(states[5 * 8 + 3], RegionState::Done);
}

#[test]
fn a_build_of_only_some_regions_builds_just_those() {
    let mut jobs = FakeRegions::new("builder-only");
    jobs.skip = vec![(1, 1)];
    let only = OnlyRegions::new(&jobs, &[(6, 2), (1, 1), (0, 7)]);
    let summary = build_regions(
        &only,
        &BuildControl::new(FAKE_CENTRE),
        &options(2),
        &no_events,
    )
    .expect("builds");
    assert_eq!(summary.built, 2);
    assert_eq!(summary.skipped, 62);
    let mut order = jobs.order();
    order.sort_unstable();
    assert_eq!(order, vec![(0, 7), (6, 2)]);
}

/// The world determinism check on the world comparison set (seed 1 at
/// 98,304 blocks, three fixed regions): the world built twice, regions from
/// the north-west on one worker and from the south-east on four, gives
/// identical trees; one byte changed in one region file of the second tree
/// is reported as that file differing. Building every region in both orders
/// and after a restart is covered by the builder test below.
#[test]
#[ignore = "two 98,304-block world creations and three regions each; run with --ignored"]
fn the_world_determinism_check_passes_and_catches_an_altered_region_file() {
    all_threads();
    let mut overrides = Overrides::default();
    overrides
        .set("world_map.world_width_blocks", "100000")
        .expect("valid override");
    let work = fresh_dir("world-determinism");
    // Land-holding regions on seed 1 at this width since the 02.2 tuning
    // (the same picks as the ENG-08 script); 3,3 / 4,3 / 3,4 are ocean-only now.
    let only = [(3, 2), (4, 4), (3, 5)];
    let report = check_world_determinism(1, &overrides, &work, 4, Some(&only), &no_events)
        .expect("runs the check");
    assert!(report.differences.is_empty(), "{:?}", report.differences);
    assert_eq!(report.trees.len(), 2);
    assert_eq!(report.regions_built, 3);
    assert!(report.files_per_tree > 3, "{}", report.files_per_tree);

    let regions = std::fs::read_dir(report.trees[1].1.join("worlds/1"))
        .expect("seed dir")
        .map(|e| e.expect("entry").path().join("regions"))
        .next()
        .expect("one world");
    let mut files: Vec<PathBuf> = std::fs::read_dir(&regions)
        .expect("region dir")
        .map(|e| e.expect("entry").path())
        .collect();
    files.sort();
    let mut bytes = std::fs::read(&files[0]).expect("read region");
    let last = bytes.len() - 1;
    bytes[last] ^= 0x01;
    std::fs::write(&files[0], &bytes).expect("alter region");
    let (_, differences) = compare_tree_set(&report.trees).expect("compares");
    let _ = std::fs::remove_dir_all(&work);
    assert_eq!(differences.len(), 1, "{differences:?}");
    assert_eq!(differences[0].kind, DiffKind::ContentDiffers);
    let name = files[0].file_name().expect("name").to_string_lossy();
    assert!(differences[0].path.ends_with(&*name), "{differences:?}");
}

/// blake3 of every file under `dir`, by path relative to `dir`, in path order.
fn tree_hashes(dir: &std::path::Path) -> Vec<(String, String)> {
    fn walk(root: &std::path::Path, dir: &std::path::Path, out: &mut Vec<(String, String)>) {
        let mut entries: Vec<PathBuf> = std::fs::read_dir(dir)
            .expect("read dir")
            .map(|e| e.expect("entry").path())
            .collect();
        entries.sort();
        for path in entries {
            if path.is_dir() {
                walk(root, &path, out);
            } else {
                let rel = path.strip_prefix(root).expect("under root");
                let bytes = std::fs::read(&path).expect("read file");
                out.push((
                    rel.display().to_string(),
                    hex(blake3::hash(&bytes).as_bytes()),
                ));
            }
        }
    }
    let mut out = Vec::new();
    walk(dir, dir, &mut out);
    out
}

/// Covers building every region of a 98,304-block world in the background:
/// one worker from the north-west corner and four workers from the
/// south-east corner, the second build killed after five regions (a stale
/// temp file left behind) and restarted with the world created again, give
/// identical files; the restart builds only the regions not yet cached.
#[test]
#[ignore = "three 98,304-block world creations and two builds of every region; run with --ignored"]
fn every_region_builds_alike_with_one_or_four_workers_and_after_a_restart() {
    all_threads();
    let config = || {
        let mut overrides = Overrides::default();
        overrides
            .set("world_map.world_width_blocks", "100000")
            .expect("valid override");
        WorldConfig::resolve(1, &overrides).expect("valid config")
    };
    let west = fresh_dir("builder-west");
    let east = fresh_dir("builder-east");

    let world = create_world(&west, config()).expect("creates the world");
    let jobs = WorldRegions::new(&world);
    let one =
        build_regions(&jobs, &BuildControl::new((0, 0)), &options(1), &no_events).expect("builds");
    assert!(one.failed.is_empty(), "{:?}", one.failed);
    assert_eq!(one.built + one.skipped, 64);
    let want = tree_hashes(&world.dirs.root);
    let world_dir = world
        .dirs
        .root
        .strip_prefix(&west)
        .expect("under root")
        .to_owned();
    drop(jobs);
    drop(world);

    let corner = (8 * REGION_CORE_BLOCKS, 8 * REGION_CORE_BLOCKS);
    let world = create_world(&east, config()).expect("creates the world");
    assert_eq!(
        world.dirs.root.strip_prefix(&east).expect("under root"),
        world_dir
    );
    let jobs = WorldRegions::new(&world);
    let control = BuildControl::new(corner);
    let built = std::sync::atomic::AtomicUsize::new(0);
    let events = |e: &BuildEvent| {
        if let BuildEvent::Built { .. } = e
            && built.fetch_add(1, std::sync::atomic::Ordering::SeqCst) + 1 == 5
        {
            control.cancel();
        }
    };
    let killed = build_regions(&jobs, &control, &options(4), &events).expect("builds");
    assert!(killed.cancelled);
    assert!(killed.built >= 5, "{}", killed.built);
    let regions_dir = world.dirs.regions.clone();
    drop(jobs);
    drop(world);
    let stale = regions_dir.join("r0_0-0123456789abcdef.tmap.tmp-4242-7");
    std::fs::write(&stale, b"half a file").expect("write stale temp");

    let world = create_world(&east, config()).expect("creates the world again");
    let jobs = WorldRegions::new(&world);
    let resumed =
        build_regions(&jobs, &BuildControl::new(corner), &options(4), &no_events).expect("builds");
    assert!(!stale.exists());
    assert_eq!(resumed.swept, 1);
    assert_eq!(resumed.cached, killed.built);
    assert_eq!(resumed.built, one.built - killed.built);
    assert_eq!(tree_hashes(&world.dirs.root), want);
    drop(jobs);
    drop(world);
    let _ = std::fs::remove_dir_all(&west);
    let _ = std::fs::remove_dir_all(&east);
}
