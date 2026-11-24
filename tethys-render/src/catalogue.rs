//! The stage/layer catalogue, built from the stage specs.

use tethys_engine::mapfile::DType;
use tethys_engine::stages::PIPELINE;
use tethys_engine::{ENGINE_VERSION, SCHEMA_VERSION};

/// Every stage in PIPELINE order with its inputs and output layer specs, in declared
/// order (D-05). `tethys layers` writes it as layers.json and `tethys serve` embeds it
/// in the JSON twin.
pub fn layers_json() -> serde_json::Value {
    let stages: Vec<serde_json::Value> = PIPELINE
        .iter()
        .map(|stage| {
            let inputs: Vec<serde_json::Value> = stage
                .inputs()
                .iter()
                .map(|(s, l)| serde_json::json!({ "stage": s, "layer": l }))
                .collect();
            let layers: Vec<serde_json::Value> = stage
                .outputs()
                .iter()
                .map(|spec| {
                    serde_json::json!({
                        "name": spec.name,
                        "units": spec.units,
                        "meaning": spec.meaning,
                        "valid_range": [spec.valid.0, spec.valid.1],
                        "dtype": match spec.dtype {
                            DType::F32 => "f32",
                            DType::U8 => "u8",
                            DType::U16 => "u16",
                        },
                        "signed": spec.signed,
                    })
                })
                .collect();
            serde_json::json!({
                "name": stage.name(),
                "code_version": stage.code_version(),
                "inputs": inputs,
                "layers": layers,
            })
        })
        .collect();
    serde_json::json!({
        "schema_version": SCHEMA_VERSION,
        "engine_version": ENGINE_VERSION,
        "stages": stages,
    })
}
