//! Continent placement on the jittered grid (D-08, D-09, D-10).
//!
//! `k = (cx, cz)` is a grid cell of side `spacing_blocks`. Each cell holds exactly
//! one square continent domain that lies strictly inside the cell, so neighbours
//! never overlap and `div_euclid(block, spacing)` finds the only candidate.

use serde_json::{Value, json};

use crate::hash::{hash, unit_f32};
use crate::params::WorldParams;
use crate::{ENGINE_VERSION, SCHEMA_VERSION};

const SALT_SIZE: u64 = 0x5349_5a45; // "SIZE"
const SALT_JITTER: u64 = 0x4a49_5454; // "JITT"
const SALT_SHAPE: u64 = 0x5348_4150; // "SHAP"
const SALT_CLIMATE: u64 = 0x434c_494d; // "CLIM"

/// Placement and scale of one continent. Horizontal positions are in blocks.
#[derive(Debug, Clone, PartialEq)]
pub struct ContinentSpec {
    pub seed: u64,
    pub k: (i32, i32),
    /// Side of the square simulated domain, a multiple of `blocks_per_cell`.
    pub size_blocks: i64,
    /// North-west corner of the domain.
    pub origin_x: i64,
    pub origin_z: i64,
    pub width_cells: u32,
    pub height_cells: u32,
    /// Blocks along one side of a simulation cell.
    pub blocks_per_cell: i64,
    pub metres_per_cell: f64,
    pub sea_level_m: f32,
    pub shape_seed: u64,
    /// Climate-band scalar in [0, 1); stored now, used from Phase 4.
    pub climate_band: f32,
}

/// Placement for `(seed, k)`: a pure function of its arguments. Uses i64 block
/// arithmetic after one exact unit-float draw per quantity; jitter truncates
/// toward zero.
pub fn continent_spec(seed: u64, k: (i32, i32), world: &WorldParams) -> ContinentSpec {
    let (cx, cz) = k;
    let spacing = world.spacing_blocks;
    let bpc = world.blocks_per_cell;

    let steps = (world.size_max_blocks - world.size_min_blocks) / bpc;
    let u_size = f64::from(unit_f32(hash(seed, SALT_SIZE, cx, cz, 0)));
    let pick = ((u_size * (steps + 1) as f64) as i64).min(steps);
    let size = world.size_min_blocks + bpc * pick;

    let slack = (spacing - size) / 2;
    let jitter = |i: u64| -> i64 {
        let u = f64::from(unit_f32(hash(seed, SALT_JITTER, cx, cz, i)));
        ((2.0 * u - 1.0) * slack as f64 * f64::from(world.jitter_frac)) as i64
    };
    let origin_x = i64::from(cx) * spacing + spacing / 2 + jitter(0) - size / 2;
    let origin_z = i64::from(cz) * spacing + spacing / 2 + jitter(1) - size / 2;

    let cells = (size / bpc) as u32;
    ContinentSpec {
        seed,
        k,
        size_blocks: size,
        origin_x,
        origin_z,
        width_cells: cells,
        height_cells: cells,
        blocks_per_cell: bpc,
        metres_per_cell: world.metres_per_block * bpc as f64,
        sea_level_m: world.sea_level_m,
        shape_seed: hash(seed, SALT_SHAPE, cx, cz, 0),
        climate_band: unit_f32(hash(seed, SALT_CLIMATE, cx, cz, 0)),
    }
}

/// The grid cell (and so the only candidate continent) containing block `(x, z)`.
pub fn continent_cell_for_block(x: i64, z: i64, world: &WorldParams) -> (i32, i32) {
    let spacing = world.spacing_blocks;
    (x.div_euclid(spacing) as i32, z.div_euclid(spacing) as i32)
}

impl ContinentSpec {
    /// Versioned continent metadata. The seed is a decimal string so JavaScript
    /// readers keep full u64 precision; nothing time- or host-dependent is included.
    pub fn to_json(&self) -> Value {
        json!({
            "schema_version": SCHEMA_VERSION,
            "engine_version": ENGINE_VERSION,
            "seed": self.seed.to_string(),
            "k": [self.k.0, self.k.1],
            "size_blocks": self.size_blocks,
            "origin_x": self.origin_x,
            "origin_z": self.origin_z,
            "width_cells": self.width_cells,
            "height_cells": self.height_cells,
            "blocks_per_cell": self.blocks_per_cell,
            "metres_per_cell": self.metres_per_cell,
            "sea_level_m": self.sea_level_m,
            "shape_seed": format!("{:016x}", self.shape_seed),
            "climate_band": self.climate_band,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hash::splitmix64;

    /// 10,000 hashed (seed, cx, cz) with cx, cz in [-50, 50].
    fn sweep() -> impl Iterator<Item = (u64, (i32, i32))> {
        (0..10_000u64).map(|i| {
            let h = hash(0x7e7_4a5e, 1, 0, 0, i);
            let cx = (h % 101) as i32 - 50;
            let cz = ((h >> 32) % 101) as i32 - 50;
            (splitmix64(h), (cx, cz))
        })
    }

    #[test]
    fn placement_sweep_stays_inside_cell_with_gap() {
        let w = WorldParams::default();
        let sp = w.spacing_blocks;
        for (seed, k) in sweep() {
            let s = continent_spec(seed, k, &w);
            assert!(
                (w.size_min_blocks..=w.size_max_blocks).contains(&s.size_blocks),
                "{s:?}"
            );
            assert_eq!(s.blocks_per_cell, w.blocks_per_cell, "{s:?}");
            assert_eq!(s.size_blocks % s.blocks_per_cell, 0, "{s:?}");
            assert_eq!(i64::from(s.width_cells) * s.blocks_per_cell, s.size_blocks);
            for (origin, c) in [(s.origin_x, k.0), (s.origin_z, k.1)] {
                let cell_lo = i64::from(c) * sp;
                assert!(origin - cell_lo >= 1, "west/north gap {s:?}");
                assert!(
                    cell_lo + sp - (origin + s.size_blocks) >= 1,
                    "east/south gap {s:?}"
                );
            }
            let last = s.size_blocks - 1;
            for (dx, dz) in [(0, 0), (last, 0), (0, last), (last, last)] {
                let cell = continent_cell_for_block(s.origin_x + dx, s.origin_z + dz, &w);
                assert_eq!(cell, k, "corner ({dx},{dz}) of {s:?}");
            }
        }
    }

    #[test]
    fn negative_blocks_map_to_negative_cells() {
        let w = WorldParams::default();
        assert_eq!(continent_cell_for_block(-1, -1, &w), (-1, -1));
        assert_eq!(
            continent_cell_for_block(0, w.spacing_blocks - 1, &w),
            (0, 0)
        );
        assert_eq!(continent_cell_for_block(-w.spacing_blocks, 0, &w), (-1, 0));
    }

    #[test]
    fn specs_are_independent_of_visit_order() {
        let w = WorldParams::default();
        let cells: Vec<(i32, i32)> = (0..100).map(|i| (i % 10 - 5, i / 10 - 5)).collect();
        let forward: Vec<_> = cells.iter().map(|&k| continent_spec(42, k, &w)).collect();
        let mut reverse: Vec<_> = cells
            .iter()
            .rev()
            .map(|&k| continent_spec(42, k, &w))
            .collect();
        reverse.reverse();
        assert_eq!(forward, reverse);
    }

    #[test]
    fn default_continents_are_400_m_cells_and_at_least_8192_blocks_wide() {
        let w = WorldParams::default();
        for seed in 1..=3 {
            let s = continent_spec(seed, (0, 0), &w);
            assert_eq!(s.metres_per_cell, 400.0, "seed {seed}");
            assert_eq!(s.blocks_per_cell, 16, "seed {seed}");
            assert!(s.size_blocks >= 8192, "seed {seed}: {s:?}");
        }
    }

    #[test]
    fn old_scale_reproduces_the_50_m_per_block_specs() {
        // 50 m blocks, 8 blocks per cell and the 4096-16384 block bounds on a 20480
        // block grid: the scale before blocks per cell became a world parameter.
        let w = WorldParams {
            metres_per_block: 50.0,
            blocks_per_cell: 8,
            size_min_blocks: 4096,
            size_max_blocks: 16384,
            spacing_blocks: 20480,
            ..WorldParams::default()
        };
        // (seed, k, width in cells, origin_x, origin_z), recorded from that scale.
        let recorded = [
            (1, (0, 0), 755, 4663, 1900),
            (2, (0, 0), 800, 2063, 2839),
            (3, (0, 0), 1410, 5756, 5151),
            (42, (-1, 2), 1188, -14753, 42497),
        ];
        for (seed, k, cells, origin_x, origin_z) in recorded {
            let s = continent_spec(seed, k, &w);
            assert_eq!(
                (s.width_cells, s.height_cells, s.origin_x, s.origin_z),
                (cells, cells, origin_x, origin_z),
                "seed {seed}"
            );
            assert_eq!(s.metres_per_cell, 400.0, "seed {seed}");
        }
    }

    #[test]
    fn largest_continent_is_2048_cells_and_fits_a_map_file() {
        let w = WorldParams {
            size_min_blocks: 32768,
            size_max_blocks: 32768,
            ..WorldParams::default()
        };
        assert_eq!(w.validate(), Ok(()));
        let s = continent_spec(1, (0, 0), &w);
        assert_eq!((s.width_cells, s.height_cells), (2048, 2048));
        let file = crate::mapfile::MapFile {
            header: crate::mapfile::Header {
                schema_version: crate::SCHEMA_VERSION,
                engine_version: ENGINE_VERSION.to_owned(),
                stage: "size".to_owned(),
                stage_code_version: 1,
                seed: s.seed,
                k: s.k,
                metres_per_cell: s.metres_per_cell,
                origin_x: s.origin_x,
                origin_z: s.origin_z,
                width: s.width_cells,
                height: s.height_cells,
                param_hash: [0; 32],
                cache_key: [0; 32],
                inputs: Vec::new(),
                world: None,
            },
            layers: Vec::new(),
        };
        let bytes = crate::mapfile::encode(&file, &[]).expect("2048 cells fit a map file");
        assert_eq!(crate::mapfile::decode(&bytes).expect("decodes"), file);
    }
}
