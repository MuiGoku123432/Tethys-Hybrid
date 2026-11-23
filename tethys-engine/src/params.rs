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
