//! The files of one world in the cache: broad tiles and sidecars, the keyed path
//! of every region, and the readers the viewer, the CLI and the game session
//! share.

use std::path::{Path, PathBuf};

use crate::mapfile::{self, LayerData, MapFile};
use crate::pipeline::{EngineError, WorldDirs, WorldSpec, read_sidecar};
use crate::stages::broad::{
    BAND_WIDTHS_SIDECAR, BROAD_LAYERS, BROAD_STAGE, Broad, BroadFiles, OLDEST_WIDTHS_SIDECAR,
    table_from_sidecar,
};
use crate::stages::region::region_key_of;
use crate::world::World;
use crate::world::cut::CROP_SIDECAR;
use crate::world::relief_cap::{Floor, RELIEF_CAP_SIDECAR};
use crate::world::sample::{BroadHeights, WorldLayout};
use crate::world::uplift_epochs::{UPLIFT_SIDECAR, UpliftEpochs};

/// The files of one world in the cache: its broad tiles and sidecars and the
/// keyed path of every region.
pub struct WorldFiles {
    pub spec: WorldSpec,
    pub key: [u8; 32],
    pub dirs: WorldDirs,
    pub broad: BroadFiles,
    region_keys: Vec<[u8; 32]>,
}

impl WorldFiles {
    pub fn new(spec: WorldSpec, key: [u8; 32], dirs: WorldDirs, broad: BroadFiles) -> WorldFiles {
        let side = spec.geometry.regions_per_side();
        let region_keys = (0..side * side)
            .map(|i| region_key_of(&key, &spec, &broad, (i % side, i / side)))
            .collect();
        WorldFiles {
            spec,
            key,
            dirs,
            broad,
            region_keys,
        }
    }

    /// The files of a world just created.
    pub fn from_world(world: &World) -> WorldFiles {
        let broad = BroadFiles {
            tiles: world.files.tiles.clone(),
            sidecars: world.files.sidecars.clone(),
        };
        WorldFiles::new(
            world.config.spec.clone(),
            world.key,
            world.dirs.clone(),
            broad,
        )
    }

    /// The files of world `spec` keyed `key` under cache root `out`, hashed
    /// from disk, or `None` when any broad tile or sidecar is missing.
    pub fn open(
        out: &Path,
        spec: &WorldSpec,
        key: [u8; 32],
    ) -> Result<Option<WorldFiles>, EngineError> {
        let dirs = WorldDirs::new(out, spec.seed, &key);
        if !dirs.world.is_dir() || !dirs.broad.is_dir() {
            return Ok(None);
        }
        // The order write_broad writes them in, which region keys follow. Only these
        // files are hashed: the history sidecar beside them is large and no region
        // key reads it.
        let mut sidecars = Vec::new();
        for name in [CROP_SIDECAR, BAND_WIDTHS_SIDECAR, OLDEST_WIDTHS_SIDECAR] {
            let path = dirs.sidecar_path(name, &key);
            let Some(file_hash) = hash_file(&path)? else {
                return Ok(None);
            };
            sidecars.push((name.to_owned(), path, file_hash));
        }
        // Plan 02.7-06: written last, and only by a world with the relief cap
        // on (whose key no other world shares).
        let cap_path = dirs.sidecar_path(RELIEF_CAP_SIDECAR, &key);
        if let Some(file_hash) = hash_file(&cap_path)? {
            sidecars.push((RELIEF_CAP_SIDECAR.to_owned(), cap_path, file_hash));
        }
        let side = spec.broad().tiles_per_side();
        let mut tiles = Vec::new();
        for tz in 0..side {
            for tx in 0..side {
                let path = dirs.broad_tile_path(BROAD_STAGE, (tx, tz), &key);
                let Some(file_hash) = hash_file(&path)? else {
                    return Ok(None);
                };
                tiles.push(((tx, tz), path, file_hash));
            }
        }
        let broad = BroadFiles { tiles, sidecars };
        Ok(Some(WorldFiles::new(spec.clone(), key, dirs, broad)))
    }

    pub fn layout(&self) -> WorldLayout {
        WorldLayout::new(&self.spec.geometry)
    }

    /// The key of region `index`.
    pub fn region_key(&self, index: (u32, u32)) -> &[u8; 32] {
        let side = self.spec.geometry.regions_per_side();
        &self.region_keys[(index.1 * side + index.0) as usize]
    }

    /// The keyed path of region `index`'s file.
    pub fn region_path(&self, index: (u32, u32)) -> PathBuf {
        self.dirs.region_path(index, self.region_key(index))
    }

    /// Whether region `index`'s file is in the cache.
    pub fn region_built(&self, index: (u32, u32)) -> bool {
        self.region_path(index).exists()
    }

    /// The broad pass's height, assembled from its tiles.
    pub fn load_broad_heights(&self) -> Result<BroadHeights, EngineError> {
        Ok(BroadHeights::new(
            &self.layout(),
            self.load_broad_layer("height")?,
        ))
    }

    /// Broad layer `name` over the whole broad grid, assembled from its tiles;
    /// codes become f32.
    pub fn load_broad_layer(&self, name: &str) -> Result<Vec<f32>, EngineError> {
        let cells = self.layout().broad_grid_cells();
        let mut grid = vec![0.0f32; (cells as usize).pow(2)];
        for (tile, path, _) in &self.broad.tiles {
            let file = mapfile::read(path)?;
            let rect = mapfile::tile_rect(cells, cells, *tile);
            paste(&mut grid, cells, rect, &layer_values(&file, name)?);
        }
        Ok(grid)
    }

    /// The whole broad pass, assembled from its tiles, each read once: every
    /// layer `write_broad` stored and both per-event tables. It equals the
    /// `Broad` the world was created with, bit for bit.
    pub fn load_broad(&self) -> Result<Broad, EngineError> {
        let spec = self.spec.broad();
        let cells = spec.cells;
        let len = (cells as usize).pow(2);
        let table = |name: &str| -> Result<Vec<f64>, EngineError> {
            let sidecar = read_sidecar(&self.dirs.sidecar_path(name, &self.key))?;
            Ok(table_from_sidecar(&sidecar)?)
        };
        let mut broad = Broad {
            spec,
            elevation: vec![0.0; len],
            low_cause: vec![0; len],
            zone_depth_m: vec![0.0; len],
            height: vec![0.0; len],
            base_elevation: vec![0.0; len],
            plateau: vec![0.0; len],
            band_widths_m: table(BAND_WIDTHS_SIDECAR)?,
            oldest_widths_m: table(OLDEST_WIDTHS_SIDECAR)?,
            uplift: None,
            body_widths_km: Vec::new(),
            body_thickness_m: Vec::new(),
            relief_cap_floor: None,
            relief_cap_removed: Vec::new(),
        };
        let cap_path = self.dirs.sidecar_path(RELIEF_CAP_SIDECAR, &self.key);
        if cap_path.exists() {
            let sidecar = read_sidecar(&cap_path)?;
            broad.relief_cap_floor =
                Some(
                    Floor::from_sidecar(&sidecar).map_err(|message| EngineError::Stage {
                        stage: BROAD_STAGE,
                        message,
                    })?,
                );
        }
        // Only worlds off the legacy history keep their uplift (plan 02.7-01).
        let uplift_path = self.dirs.sidecar_path(UPLIFT_SIDECAR, &self.key);
        if uplift_path.exists() {
            let sidecar = read_sidecar(&uplift_path)?;
            broad.uplift = Some(UpliftEpochs::from_sidecar(&sidecar, &self.key).map_err(
                |message| EngineError::Stage {
                    stage: BROAD_STAGE,
                    message,
                },
            )?);
        }
        let name = |i: usize| BROAD_LAYERS[i].name;
        for (tile, path, _) in &self.broad.tiles {
            let file = mapfile::read(path)?;
            let rect = mapfile::tile_rect(cells, cells, *tile);
            paste(
                &mut broad.elevation,
                cells,
                rect,
                f32_layer(&file, name(0))?,
            );
            paste(&mut broad.low_cause, cells, rect, u8_layer(&file, name(1))?);
            paste(
                &mut broad.zone_depth_m,
                cells,
                rect,
                f32_layer(&file, name(2))?,
            );
            paste(&mut broad.height, cells, rect, f32_layer(&file, name(3))?);
            paste(
                &mut broad.base_elevation,
                cells,
                rect,
                f32_layer(&file, name(4))?,
            );
            paste(&mut broad.plateau, cells, rect, f32_layer(&file, name(5))?);
        }
        Ok(broad)
    }

    /// Region `index`'s file, or `None` when it is not built.
    pub fn read_region(&self, index: (u32, u32)) -> Result<Option<MapFile>, EngineError> {
        match mapfile::read(&self.region_path(index)) {
            Ok(file) => Ok(Some(file)),
            Err(mapfile::MapFileError::Io(e)) if e.kind() == std::io::ErrorKind::NotFound => {
                Ok(None)
            }
            Err(e) => Err(e.into()),
        }
    }

    /// Region `index`'s core heights, or `None` when it is not built.
    pub fn load_region_height(&self, index: (u32, u32)) -> Result<Option<Vec<f32>>, EngineError> {
        self.load_region_layer(index, "height")
    }

    /// Region `index`'s core values of layer `name` (codes as f32), or `None`
    /// when it is not built.
    pub fn load_region_layer(
        &self,
        index: (u32, u32),
        name: &str,
    ) -> Result<Option<Vec<f32>>, EngineError> {
        let Some(file) = self.read_region(index)? else {
            return Ok(None);
        };
        Ok(Some(layer_values(&file, name)?))
    }

    /// The broad tile holding broad grid cell (`gx`, `gz`).
    pub fn read_broad_tile(
        &self,
        (gx, gz): (u32, u32),
    ) -> Result<(MapFile, (u32, u32)), EngineError> {
        let side = self.spec.broad().tiles_per_side();
        let tile = (gx / mapfile::TILE_CELLS, gz / mapfile::TILE_CELLS);
        let (_, path, _) = &self.broad.tiles[(tile.1 * side + tile.0) as usize];
        let (x0, z0, _, _) =
            mapfile::tile_rect(self.spec.broad().cells, self.spec.broad().cells, tile);
        Ok((mapfile::read(path)?, (gx - x0, gz - z0)))
    }
}

/// Layer `name` of `file`.
fn layer_data<'f>(file: &'f MapFile, name: &str) -> Result<&'f LayerData, EngineError> {
    file.layers
        .iter()
        .find(|l| l.name == name)
        .map(|l| &l.data)
        .ok_or_else(|| EngineError::Stage {
            stage: "world",
            message: format!("{} file lacks a {name} layer", file.header.stage),
        })
}

/// Layer `name` of `file` as f32 values, codes converted.
fn layer_values(file: &MapFile, name: &str) -> Result<Vec<f32>, EngineError> {
    Ok(match layer_data(file, name)? {
        LayerData::F32(v) => v.clone(),
        LayerData::U8(v) => v.iter().map(|&b| f32::from(b)).collect(),
        LayerData::U16(v) => v.iter().map(|&b| f32::from(b)).collect(),
    })
}

/// F32 layer `name` of `file`, as stored.
fn f32_layer<'f>(file: &'f MapFile, name: &str) -> Result<&'f [f32], EngineError> {
    match layer_data(file, name)? {
        LayerData::F32(v) => Ok(v),
        _ => Err(layer_type_error(file, name, "f32")),
    }
}

/// U8 layer `name` of `file`, as stored.
fn u8_layer<'f>(file: &'f MapFile, name: &str) -> Result<&'f [u8], EngineError> {
    match layer_data(file, name)? {
        LayerData::U8(v) => Ok(v),
        _ => Err(layer_type_error(file, name, "u8")),
    }
}

fn layer_type_error(file: &MapFile, name: &str, want: &str) -> EngineError {
    EngineError::Stage {
        stage: "world",
        message: format!("{} file's {name} layer is not {want}", file.header.stage),
    }
}

/// Copies one tile's `values` into the row-major `cells` x `cells` grid at the
/// tile rectangle (`x0`, `z0`, `w`, `h`).
fn paste<T: Copy>(grid: &mut [T], cells: u32, (x0, z0, w, h): (u32, u32, u32, u32), values: &[T]) {
    let w = w as usize;
    for row in 0..h as usize {
        let dst = (z0 as usize + row) * cells as usize + x0 as usize;
        grid[dst..dst + w].copy_from_slice(&values[row * w..(row + 1) * w]);
    }
}

/// blake3 of the file at `path`, or `None` when it does not exist.
fn hash_file(path: &Path) -> Result<Option<[u8; 32]>, EngineError> {
    match std::fs::read(path) {
        Ok(bytes) => Ok(Some(*blake3::hash(&bytes).as_bytes())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.into()),
    }
}
