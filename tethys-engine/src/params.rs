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
    /// Horizontal scale in metres per block (D-10).
    pub metres_per_block: f64,
    /// Height datum in metres; all heights are relative to it (D-10).
    pub sea_level_m: f32,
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
            metres_per_block: 20.0,
            sea_level_m: 0.0,
            size_min_blocks: 4096,
            size_max_blocks: 16384,
            spacing_blocks: 20480,
            jitter_frac: 0.8,
            experimental_small_sizes: false,
        }
    }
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
}
