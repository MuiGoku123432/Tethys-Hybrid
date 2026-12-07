//! Parameter sections, JSON overrides and canonical parameter bytes (D-06).
//!
//! Overrides are a JSON document `{ "section": { "field": value } }` laid over the
//! Rust defaults. The canonical bytes of a section are `serde_json::to_vec` of the
//! resolved struct, so field order is the struct's declaration order and the
//! override document's key order never matters.

use std::fmt;

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

/// A parameter problem, naming the offending `section.field` (or section).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParamError {
    pub field: String,
    pub message: String,
}

impl ParamError {
    fn new(field: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            field: field.into(),
            message: message.into(),
        }
    }
}

impl fmt::Display for ParamError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "invalid parameter {}: {}", self.field, self.message)
    }
}

impl std::error::Error for ParamError {}

/// Seed-independent world parameters: horizontal scale, sea-level datum and the
/// continent grid.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct WorldParams {
    /// Horizontal scale in metres per block (D-07, D-10). With `blocks_per_cell`
    /// it sets the simulation cell: 25 m x 16 blocks is a 400 m cell.
    pub metres_per_block: f64,
    /// Height datum in metres; all heights are relative to it (D-10).
    pub sea_level_m: f32,
    /// Blocks along one side of a simulation cell: a power of two in 4..=32. Every
    /// continent size is a whole number of cells.
    pub blocks_per_cell: i64,
    /// Smallest continent domain side, in blocks.
    pub size_min_blocks: i64,
    /// Largest continent domain side, in blocks.
    pub size_max_blocks: i64,
    /// Side of one continent grid cell, in blocks (D-08).
    pub spacing_blocks: i64,
    /// Fraction of the free slack a continent centre may move from its cell centre.
    pub jitter_frac: f32,
    /// EXPERIMENTAL / test-only, D-17: allows continent sizes below 4096 blocks
    /// (floor 256). No acceptance check depends on it.
    pub experimental_small_sizes: bool,
}

impl Default for WorldParams {
    fn default() -> Self {
        Self {
            metres_per_block: 25.0,
            sea_level_m: 0.0,
            blocks_per_cell: 16,
            size_min_blocks: 8192,
            size_max_blocks: 32768,
            spacing_blocks: 40960,
            jitter_frac: 0.8,
            experimental_small_sizes: false,
        }
    }
}

/// Largest continent domain side, in blocks: 2048 cells at 16 blocks per cell.
const SIZE_MAX_BLOCKS: i64 = 32768;
/// Smallest size without the experimental override (D-17).
const SIZE_FLOOR_BLOCKS: i64 = 4096;
/// Smallest size with `experimental_small_sizes` (D-17, test-only).
const SIZE_FLOOR_EXPERIMENTAL_BLOCKS: i64 = 256;
/// Ocean margin every grid cell keeps beyond its largest continent.
const SPACING_MARGIN_BLOCKS: i64 = 512;
/// Upper bound on grid spacing; keeps `cell * spacing` far from i64 overflow.
const SPACING_MAX_BLOCKS: i64 = 1 << 20;

impl WorldParams {
    /// Checks every field against its allowed range, naming the first bad field.
    pub fn validate(&self) -> Result<(), ParamError> {
        let bpc = self.blocks_per_cell;
        if !(4..=32).contains(&bpc) || bpc.count_ones() != 1 {
            return Err(world_error(
                "blocks_per_cell",
                "must be a power of two in 4..=32",
            ));
        }
        let floor = if self.experimental_small_sizes {
            SIZE_FLOOR_EXPERIMENTAL_BLOCKS
        } else {
            SIZE_FLOOR_BLOCKS
        };
        let size_rule = if self.experimental_small_sizes {
            format!(
                "must be a multiple of world.blocks_per_cell ({bpc}) in \
                 {floor}..={SIZE_MAX_BLOCKS} (experimental/test-only floor)"
            )
        } else {
            format!(
                "must be a multiple of world.blocks_per_cell ({bpc}) in \
                 {floor}..={SIZE_MAX_BLOCKS} (smaller sizes need \
                 world.experimental_small_sizes, which is experimental/test-only)"
            )
        };
        for (field, size) in [
            ("size_min_blocks", self.size_min_blocks),
            ("size_max_blocks", self.size_max_blocks),
        ] {
            if !(floor..=SIZE_MAX_BLOCKS).contains(&size) || size % bpc != 0 {
                return Err(world_error(field, &size_rule));
            }
        }
        let max_cells = i64::from(crate::mapfile::MAX_DIM);
        if self.size_max_blocks / bpc > max_cells {
            return Err(world_error(
                "size_max_blocks",
                &format!(
                    "must be at most {max_cells} cells of world.blocks_per_cell ({bpc}) \
                     blocks, the map-file limit"
                ),
            ));
        }
        if self.size_min_blocks > self.size_max_blocks {
            return Err(world_error(
                "size_min_blocks",
                "must not exceed world.size_max_blocks",
            ));
        }
        let spacing_min = self.size_max_blocks + SPACING_MARGIN_BLOCKS;
        if !(spacing_min..=SPACING_MAX_BLOCKS).contains(&self.spacing_blocks) {
            return Err(world_error(
                "spacing_blocks",
                &format!(
                    "must be in {spacing_min}..={SPACING_MAX_BLOCKS} \
                     (world.size_max_blocks + {SPACING_MARGIN_BLOCKS} at least)"
                ),
            ));
        }
        if !(0.0..=0.95).contains(&self.jitter_frac) {
            return Err(world_error("jitter_frac", "must be in 0..=0.95"));
        }
        if !(1.0..=100.0).contains(&self.metres_per_block) {
            return Err(world_error(
                "metres_per_block",
                "must be finite and in 1..=100",
            ));
        }
        if !(-1000.0..=1000.0).contains(&self.sea_level_m) {
            return Err(world_error(
                "sea_level_m",
                "must be finite and in -1000..=1000",
            ));
        }
        Ok(())
    }
}

fn world_error(field: &str, message: &str) -> ParamError {
    ParamError::new(format!("world.{field}"), message)
}

/// Settings of the finite world, kept in their own `world_map` section so the
/// per-tile `world` section's bytes, and every per-tile key, stay as they were.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct WorldMapParams {
    /// Requested side of the playable square world, in blocks. Accepted from
    /// 100,000 to 400,000 and snapped so every grid lines up
    /// ([`WorldMapParams::geometry`]); the correction is reported, never refused.
    pub world_width_blocks: i64,
    /// Side of a broad-pass cell, in blocks: 32 (800 m) or 64 (1.6 km). Unset
    /// picks 32 up to a playable width of 294,912 blocks and 64 above it, which
    /// bounds the broad pass's memory at the largest widths.
    pub broad_cell_blocks: Option<i64>,
}

impl Default for WorldMapParams {
    fn default() -> Self {
        Self {
            world_width_blocks: 200_000,
            broad_cell_blocks: None,
        }
    }
}

/// Side of a whole-world tectonic cell, in blocks (4.8 km at 25 m per block).
pub const COARSE_CELL_BLOCKS: i64 = 192;
/// Side of a regional detail cell, in blocks (400 m).
pub const DETAIL_CELL_BLOCKS: i64 = 16;
/// Horizontal scale of the world path, in metres per block.
pub const WORLD_METRES_PER_BLOCK: f64 = 25.0;
/// Side of a region core, in detail cells.
pub const REGION_CORE_CELLS: u32 = 768;
/// Side of a region core, in blocks: 64 coarse cells.
pub const REGION_CORE_BLOCKS: i64 = REGION_CORE_CELLS as i64 * DETAIL_CELL_BLOCKS;
/// Margin computed around each region core and cropped away, in detail cells.
pub const REGION_MARGIN_CELLS: u32 = 256;
/// The simulated wrapped domain is the playable width times 3/2, snapped. The
/// hidden half-width of ocean lets the crop window keep most land off its
/// border band.
const DOMAIN_NUM: i64 = 3;
const DOMAIN_DEN: i64 = 2;
const WIDTH_MIN_BLOCKS: i64 = 100_000;
const WIDTH_MAX_BLOCKS: i64 = 400_000;
/// Snapped playable widths lie between 8 and 32 region cores (98,304..=393,216).
const PLAYABLE_CORES: std::ops::RangeInclusive<i64> = 8..=32;
/// Widest playable width that keeps the 32-block broad cell by default.
const BROAD_FINE_MAX_BLOCKS: i64 = 294_912;

/// The snapped world: every width is a whole number of region cores whose coarse
/// cell count has only 2, 3 and 5 as factors, so the periodic FFT stays cheap and
/// the coarse, broad and detail grids line up exactly.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorldGeometry {
    /// The width that was asked for, before snapping.
    pub requested_width_blocks: i64,
    /// Side of the playable square, in blocks.
    pub playable_blocks: i64,
    /// Side of the simulated wrapped domain, in blocks.
    pub domain_blocks: i64,
    /// Side of a broad-pass cell, in blocks.
    pub broad_cell_blocks: i64,
}

impl WorldGeometry {
    /// Coarse tectonic cells along the playable side.
    pub fn coarse_cells(&self) -> i64 {
        self.playable_blocks / COARSE_CELL_BLOCKS
    }

    /// Coarse tectonic cells along the wrapped domain's side.
    pub fn domain_coarse_cells(&self) -> i64 {
        self.domain_blocks / COARSE_CELL_BLOCKS
    }

    /// Broad cells along the playable side.
    pub fn broad_cells(&self) -> i64 {
        self.playable_blocks / self.broad_cell_blocks
    }

    /// Region cores along the playable side.
    pub fn regions_per_side(&self) -> u32 {
        (self.playable_blocks / REGION_CORE_BLOCKS) as u32
    }

    /// A note naming the requested and snapped widths, when they differ.
    pub fn correction(&self) -> Option<String> {
        (self.requested_width_blocks != self.playable_blocks).then(|| {
            format!(
                "world_map.world_width_blocks {} snapped to {} ({} region cores of \
                 {REGION_CORE_BLOCKS} blocks, {} coarse cells)",
                self.requested_width_blocks,
                self.playable_blocks,
                self.regions_per_side(),
                self.coarse_cells()
            )
        })
    }
}

impl WorldMapParams {
    /// Checks the ranges, then snaps the width and derives the world's geometry.
    pub fn geometry(&self) -> Result<WorldGeometry, ParamError> {
        let width = self.world_width_blocks;
        if !(WIDTH_MIN_BLOCKS..=WIDTH_MAX_BLOCKS).contains(&width) {
            return Err(world_map_error(
                "world_width_blocks",
                &format!("must be in {WIDTH_MIN_BLOCKS}..={WIDTH_MAX_BLOCKS}"),
            ));
        }
        let playable_blocks = snap_cores(width, PLAYABLE_CORES) * REGION_CORE_BLOCKS;
        let domain_target = playable_blocks * DOMAIN_NUM / DOMAIN_DEN;
        let domain_cores = snap_cores(domain_target, 1..=domain_target / REGION_CORE_BLOCKS + 8);
        let broad_cell_blocks = match self.broad_cell_blocks {
            None if playable_blocks > BROAD_FINE_MAX_BLOCKS => 64,
            None => 32,
            Some(cell @ (32 | 64)) => cell,
            Some(_) => {
                return Err(world_map_error("broad_cell_blocks", "must be 32 or 64"));
            }
        };
        Ok(WorldGeometry {
            requested_width_blocks: width,
            playable_blocks,
            domain_blocks: domain_cores * REGION_CORE_BLOCKS,
            broad_cell_blocks,
        })
    }
}

/// The region-core count in `cores` nearest to `blocks` whose coarse cell count is
/// 2-3-5-smooth; a tie goes to the smaller count.
fn snap_cores(blocks: i64, cores: std::ops::RangeInclusive<i64>) -> i64 {
    let coarse_per_core = REGION_CORE_BLOCKS / COARSE_CELL_BLOCKS;
    let mut best: Option<(i64, i64)> = None;
    for n in cores {
        if !is_smooth(n * coarse_per_core) {
            continue;
        }
        let distance = (n * REGION_CORE_BLOCKS - blocks).abs();
        if best.is_none_or(|(_, d)| distance < d) {
            best = Some((n, distance));
        }
    }
    best.map_or(0, |(n, _)| n)
}

/// Whether `n` has no prime factor other than 2, 3 and 5.
fn is_smooth(mut n: i64) -> bool {
    if n < 1 {
        return false;
    }
    for p in [2, 3, 5] {
        while n % p == 0 {
            n /= p;
        }
    }
    n == 1
}

fn world_map_error(field: &str, message: &str) -> ParamError {
    ParamError::new(format!("world_map.{field}"), message)
}

/// Named sets of world-only settings ([`Overrides::apply_preset`]), each a
/// list of `SECTION.FIELD` paths and raw values as `--set` takes them.
///
/// `breathe`: the four settings of the final 02.6 contact rule (phase 02.6
/// "room to breathe", DEC-P25-10/17); under it the coast cut, late centres,
/// terrane weld and inland-sea shelf are defaults already.
pub const PRESETS: &[(&str, &[(&str, &str)])] = &[(
    "breathe",
    &[
        ("history.contact", "proportional"),
        ("history.overlap", "stiff"),
        ("history.contact_measure", "length"),
        ("history.dispersal.budget", "0.5"),
    ],
)];

/// Parameter overrides: a JSON object of section objects.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Overrides {
    sections: Map<String, Value>,
}

impl Overrides {
    /// The override object for one section, if any.
    pub fn section(&self, name: &str) -> Option<&Value> {
        self.sections.get(name)
    }

    /// Parses an override document; the top level and every section must be objects.
    pub fn from_json_bytes(bytes: &[u8]) -> Result<Overrides, ParamError> {
        let value: Value = serde_json::from_slice(bytes)
            .map_err(|e| ParamError::new("params", format!("not valid JSON: {e}")))?;
        let Value::Object(sections) = value else {
            return Err(ParamError::new(
                "params",
                "top level must be a JSON object of sections",
            ));
        };
        if let Some((name, _)) = sections.iter().find(|(_, v)| !v.is_object()) {
            return Err(ParamError::new(
                name.as_str(),
                "section must be a JSON object",
            ));
        }
        Ok(Overrides { sections })
    }

    /// Sets `section.field` from a raw value: parsed as JSON, else taken as a string.
    pub fn set(&mut self, path: &str, raw: &str) -> Result<(), ParamError> {
        let Some((section, field)) = path
            .split_once('.')
            .filter(|(s, f)| !s.is_empty() && !f.is_empty())
        else {
            return Err(ParamError::new(path, "expected SECTION.FIELD"));
        };
        let value = serde_json::from_str(raw).unwrap_or_else(|_| Value::String(raw.to_owned()));
        let entry = self
            .sections
            .entry(section)
            .or_insert_with(|| Value::Object(Map::new()));
        let Value::Object(fields) = entry else {
            return Err(ParamError::new(section, "section must be a JSON object"));
        };
        fields.insert(field.to_owned(), value);
        Ok(())
    }

    /// Lays the named preset (`PRESETS`) under these overrides: each of its
    /// settings is set unless the overrides already set that field, so an
    /// explicit setting always wins whatever its place on the command line.
    /// The preset's values go in through [`Overrides::set`], so a world made
    /// with it has the same overrides, key and bytes as one with its settings
    /// spelled out.
    pub fn apply_preset(&mut self, name: &str) -> Result<(), ParamError> {
        let Some((_, settings)) = PRESETS.iter().find(|(preset, _)| *preset == name) else {
            let known: Vec<&str> = PRESETS.iter().map(|(preset, _)| *preset).collect();
            return Err(ParamError::new(
                "preset",
                format!("unknown preset {name:?} (known: {})", known.join(", ")),
            ));
        };
        for (path, raw) in *settings {
            let (section, field) = path
                .split_once('.')
                .expect("preset paths are SECTION.FIELD");
            let explicit = self
                .section(section)
                .and_then(Value::as_object)
                .is_some_and(|fields| fields.contains_key(field));
            if !explicit {
                self.set(path, raw)?;
            }
        }
        Ok(())
    }

    /// These overrides without `fields` of section `name`, and those fields
    /// as an object (`None` when the section names none of them). A section
    /// that is not an object stays as given. Lets a stage section carry
    /// world-only fields (plan 02.7-06: `relief.cap`) that its per-tile
    /// stage refuses.
    pub fn split_fields(&self, name: &str, fields: &[&str]) -> (Overrides, Option<Value>) {
        let mut rest = self.clone();
        let Some(Value::Object(section)) = rest.sections.get_mut(name) else {
            return (rest, None);
        };
        let mut taken = Map::new();
        for field in fields {
            if let Some(v) = section.remove(*field) {
                taken.insert((*field).to_owned(), v);
            }
        }
        if section.is_empty() {
            rest.sections.remove(name);
        }
        let taken = (!taken.is_empty()).then_some(Value::Object(taken));
        (rest, taken)
    }

    /// Rejects any section not in `allowed`, naming it.
    pub fn check_sections(&self, allowed: &[&str]) -> Result<(), ParamError> {
        match self
            .sections
            .keys()
            .find(|name| !allowed.contains(&name.as_str()))
        {
            Some(name) => Err(ParamError::new(name.as_str(), "unknown parameter section")),
            None => Ok(()),
        }
    }
}

/// Resolves one section: overrides laid over `T::default()`, returning the struct
/// and its canonical bytes. Unknown or ill-typed fields name `{section_name}.{field}`.
pub fn resolve_section<T>(
    section: Option<&Value>,
    section_name: &str,
) -> Result<(T, Vec<u8>), ParamError>
where
    T: Default + Serialize + DeserializeOwned,
{
    let defaults = to_object(&T::default(), section_name)?;
    let overrides = match section {
        None => Map::new(),
        Some(Value::Object(map)) => map.clone(),
        Some(_) => {
            return Err(ParamError::new(
                section_name,
                "section must be a JSON object",
            ));
        }
    };

    // Check fields one at a time so every error names the exact field.
    let mut merged = defaults.clone();
    for (field, value) in &overrides {
        let name = format!("{section_name}.{field}");
        if !defaults.contains_key(field) {
            return Err(ParamError::new(name, "unknown field"));
        }
        let mut probe = defaults.clone();
        probe.insert(field.clone(), value.clone());
        serde_json::from_value::<T>(Value::Object(probe))
            .map_err(|e| ParamError::new(name, e.to_string()))?;
        merged.insert(field.clone(), value.clone());
    }

    let resolved: T = serde_json::from_value(Value::Object(merged))
        .map_err(|e| ParamError::new(section_name, e.to_string()))?;
    let bytes =
        serde_json::to_vec(&resolved).map_err(|e| ParamError::new(section_name, e.to_string()))?;
    Ok((resolved, bytes))
}

fn to_object<T: Serialize>(
    value: &T,
    section_name: &str,
) -> Result<Map<String, Value>, ParamError> {
    match serde_json::to_value(value) {
        Ok(Value::Object(map)) => Ok(map),
        Ok(_) => Err(ParamError::new(
            section_name,
            "parameter struct must serialise to an object",
        )),
        Err(e) => Err(ParamError::new(section_name, e.to_string())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolve_without_overrides_gives_defaults() {
        let (world, bytes): (WorldParams, _) = resolve_section(None, "world").unwrap();
        assert_eq!(world, WorldParams::default());
        assert_eq!(bytes, serde_json::to_vec(&WorldParams::default()).unwrap());
    }

    #[test]
    fn unknown_field_is_named() {
        let section = serde_json::json!({ "bogus": 1 });
        let err = resolve_section::<WorldParams>(Some(&section), "world").unwrap_err();
        assert_eq!(err.field, "world.bogus");
    }

    #[test]
    fn ill_typed_field_is_named() {
        let section = serde_json::json!({ "jitter_frac": "abc" });
        let err = resolve_section::<WorldParams>(Some(&section), "world").unwrap_err();
        assert_eq!(err.field, "world.jitter_frac");
    }

    fn world_with(f: impl FnOnce(&mut WorldParams)) -> WorldParams {
        let mut w = WorldParams::default();
        f(&mut w);
        w
    }

    fn invalid_field(w: &WorldParams) -> String {
        w.validate().expect_err("expected a validation error").field
    }

    #[test]
    fn defaults_are_25_m_blocks_in_400_m_cells_with_doubled_size_bounds() {
        let w = WorldParams::default();
        assert_eq!(w.metres_per_block, 25.0);
        assert_eq!(w.blocks_per_cell, 16);
        assert_eq!((w.size_min_blocks, w.size_max_blocks), (8192, 32768));
        assert_eq!(w.spacing_blocks, 40960);
        assert_eq!(w.validate(), Ok(()));
    }

    #[test]
    fn validate_rejects_sizes_outside_bounds() {
        let w = world_with(|w| w.size_min_blocks = 4096 - 16);
        assert_eq!(invalid_field(&w), "world.size_min_blocks");
        let w = world_with(|w| w.size_max_blocks = 32768 + 16);
        assert_eq!(invalid_field(&w), "world.size_max_blocks");
    }

    #[test]
    fn validate_rejects_sizes_not_a_whole_number_of_cells() {
        // 8200 is a multiple of 8 but not of the default 16 blocks per cell.
        for (field, w) in [
            (
                "world.size_min_blocks",
                world_with(|w| w.size_min_blocks = 8200),
            ),
            (
                "world.size_max_blocks",
                world_with(|w| w.size_max_blocks = 32760),
            ),
        ] {
            let err = w
                .validate()
                .expect_err("size is not a whole number of cells");
            assert_eq!(err.field, field);
            assert!(err.message.contains("world.blocks_per_cell"), "{err}");
        }
        // The same size passes at 8 blocks per cell.
        let w = world_with(|w| {
            w.blocks_per_cell = 8;
            w.size_min_blocks = 8200;
        });
        assert_eq!(w.validate(), Ok(()));
    }

    #[test]
    fn validate_accepts_only_powers_of_two_from_4_to_32_blocks_per_cell() {
        for ok in [4, 8, 16, 32] {
            let w = world_with(|w| {
                w.blocks_per_cell = ok;
                w.size_max_blocks = 16384;
            });
            assert_eq!(w.validate(), Ok(()), "blocks_per_cell {ok}");
        }
        for bad in [0, 1, 2, 3, 12, 24, 64, -16] {
            assert_eq!(
                invalid_field(&world_with(|w| w.blocks_per_cell = bad)),
                "world.blocks_per_cell",
                "blocks_per_cell {bad}"
            );
        }
    }

    #[test]
    fn validate_rejects_continents_wider_than_a_map_file() {
        // 32768 blocks at 4 blocks per cell would be 8192 cells; map files hold 4096.
        let w = world_with(|w| w.blocks_per_cell = 4);
        let err = w.validate().expect_err("8192 cells do not fit a map file");
        assert_eq!(err.field, "world.size_max_blocks");
        assert!(err.message.contains("4096 cells"), "{err}");
        let w = world_with(|w| {
            w.blocks_per_cell = 4;
            w.size_max_blocks = 16384;
        });
        assert_eq!(w.validate(), Ok(()));
    }

    #[test]
    fn validate_rejects_min_above_max() {
        let w = world_with(|w| {
            w.size_min_blocks = 16384;
            w.size_max_blocks = 8192;
        });
        assert_eq!(invalid_field(&w), "world.size_min_blocks");
    }

    #[test]
    fn experimental_small_sizes_lowers_floor_to_256() {
        let w = world_with(|w| {
            w.experimental_small_sizes = true;
            w.size_min_blocks = 256;
        });
        assert_eq!(w.validate(), Ok(()));
        let w = world_with(|w| {
            w.experimental_small_sizes = true;
            w.size_min_blocks = 240;
        });
        assert_eq!(invalid_field(&w), "world.size_min_blocks");
    }

    #[test]
    fn validate_rejects_spacing_without_margin() {
        let w = world_with(|w| w.spacing_blocks = 32768 + 511);
        assert_eq!(invalid_field(&w), "world.spacing_blocks");
        let w = world_with(|w| w.spacing_blocks = 32768 + 512);
        assert_eq!(w.validate(), Ok(()));
        let w = world_with(|w| w.spacing_blocks = i64::MAX / 2);
        assert_eq!(invalid_field(&w), "world.spacing_blocks");
    }

    #[test]
    fn validate_bounds_jitter_scale_and_sea_level() {
        for ok in [0.0, 0.95] {
            assert_eq!(world_with(|w| w.jitter_frac = ok).validate(), Ok(()));
        }
        for bad in [-0.01, 0.96, f32::NAN] {
            assert_eq!(
                invalid_field(&world_with(|w| w.jitter_frac = bad)),
                "world.jitter_frac"
            );
        }
        for bad in [0.5, 100.5, f64::NAN, f64::INFINITY] {
            let w = world_with(|w| w.metres_per_block = bad);
            assert_eq!(invalid_field(&w), "world.metres_per_block");
        }
        for bad in [-1000.5, 1000.5, f32::NAN] {
            assert_eq!(
                invalid_field(&world_with(|w| w.sea_level_m = bad)),
                "world.sea_level_m"
            );
        }
    }

    fn geometry_for(width: i64) -> WorldGeometry {
        WorldMapParams {
            world_width_blocks: width,
            ..WorldMapParams::default()
        }
        .geometry()
        .expect("width in range")
    }

    #[test]
    fn default_width_snaps_to_196608_with_1024_coarse_cells_and_16_regions() {
        let (map, _): (WorldMapParams, _) = resolve_section(None, "world_map").unwrap();
        assert_eq!(map.world_width_blocks, 200_000);
        let g = map.geometry().unwrap();
        assert_eq!(g.playable_blocks, 196_608);
        assert_eq!(g.coarse_cells(), 1024);
        assert_eq!(g.domain_blocks, 294_912);
        assert_eq!(g.domain_coarse_cells(), 1536);
        assert_eq!(g.regions_per_side(), 16);
        assert_eq!(g.broad_cell_blocks, 32);
        assert_eq!(g.broad_cells(), 6144);
        assert!(g.correction().is_some(), "200,000 is not on the snap grid");
    }

    #[test]
    fn range_ends_snap_to_98304_and_393216() {
        let low = geometry_for(100_000);
        assert_eq!((low.playable_blocks, low.domain_blocks), (98_304, 147_456));
        let high = geometry_for(400_000);
        assert_eq!(
            (high.playable_blocks, high.domain_blocks),
            (393_216, 589_824)
        );
        assert_eq!(high.domain_coarse_cells(), 3072);
    }

    #[test]
    fn widths_outside_100k_to_400k_are_rejected_by_name() {
        for bad in [99_999, 400_001] {
            let map = WorldMapParams {
                world_width_blocks: bad,
                ..WorldMapParams::default()
            };
            let err = map.geometry().expect_err("out of range");
            assert_eq!(err.field, "world_map.world_width_blocks", "{bad}");
            assert!(err.message.contains("100000..=400000"), "{err}");
        }
    }

    #[test]
    fn a_width_whose_nearest_multiple_is_not_smooth_snaps_to_the_nearest_smooth_one() {
        // 11 region cores is 704 coarse cells (11 is prime); 10 and 12 cores are
        // smooth, and 10.6 cores is nearer to 10.
        let g = geometry_for(130_000);
        assert_eq!(g.playable_blocks, 10 * 12_288);
        assert_eq!(g.coarse_cells(), 640);
        let note = g.correction().expect("the correction is reported");
        assert!(note.contains("130000") && note.contains("122880"), "{note}");
        assert_eq!(geometry_for(196_608).correction(), None);
    }

    #[test]
    fn every_snapped_width_lines_up_all_three_grids_with_a_smooth_coarse_count() {
        let smooth = |mut n: i64| {
            for p in [2, 3, 5] {
                while n % p == 0 {
                    n /= p;
                }
            }
            n == 1
        };
        for width in (100_000..=400_000).step_by(1_000) {
            let g = geometry_for(width);
            for blocks in [g.playable_blocks, g.domain_blocks] {
                assert_eq!(blocks % 12_288, 0, "{width}");
                assert!(smooth(blocks / 192), "{width}");
            }
            assert!(g.domain_blocks > g.playable_blocks, "{width}");
            assert!(
                g.domain_coarse_cells() as u64 <= crate::stages::tectonics::MAX_WORLD_COARSE_CELLS,
                "{width}"
            );
            assert_eq!(g.playable_blocks % g.broad_cell_blocks, 0, "{width}");
            assert_eq!(192 % g.broad_cell_blocks, 0, "{width}");
        }
    }

    #[test]
    fn broad_cell_doubles_above_294912_blocks_unless_set() {
        assert_eq!(geometry_for(294_912).broad_cell_blocks, 32);
        assert_eq!(geometry_for(320_000).broad_cell_blocks, 64);
        let set = WorldMapParams {
            world_width_blocks: 400_000,
            broad_cell_blocks: Some(32),
        };
        assert_eq!(set.geometry().unwrap().broad_cell_blocks, 32);
        let bad = WorldMapParams {
            broad_cell_blocks: Some(48),
            ..WorldMapParams::default()
        };
        assert_eq!(
            bad.geometry().unwrap_err().field,
            "world_map.broad_cell_blocks"
        );
    }

    #[test]
    fn set_parses_json_or_falls_back_to_string() {
        let mut o = Overrides::default();
        o.set("relief.noise", "abc").unwrap();
        o.set("crust.land_height_m", "300").unwrap();
        assert_eq!(
            o.section("relief"),
            Some(&serde_json::json!({ "noise": "abc" }))
        );
        assert_eq!(
            o.section("crust"),
            Some(&serde_json::json!({ "land_height_m": 300 }))
        );
    }

    #[test]
    fn set_requires_section_dot_field() {
        let mut o = Overrides::default();
        let err = o.set("nodot", "1").unwrap_err();
        assert_eq!(err.field, "nodot");
    }

    #[test]
    fn check_sections_names_unknown_section() {
        let o = Overrides::from_json_bytes(br#"{"world":{},"bogus":{}}"#).unwrap();
        assert_eq!(o.check_sections(&["world"]).unwrap_err().field, "bogus");
        assert_eq!(o.check_sections(&["world", "bogus"]), Ok(()));
    }
}
