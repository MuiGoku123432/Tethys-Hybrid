//! The finite-world twin: `/world` (the world view as JSON), `/world/cell` (one
//! playable block's values) and `/world/map.png` (the whole world, or one region).
//! They read a world already in the cache, made by `tethys world generate` or the
//! viewer, through the same `tethys_render::world` code the world viewer draws with.
//! Every height comes with the surface block y the column rule builds from it, so an
//! agent sees the world in Minecraft units as the viewer's "Minecraft units" box does.

use std::collections::BTreeMap;
use std::sync::{Arc, PoisonError};

use axum::extract::{Query, State};
use axum::http::{HeaderMap, header};
use axum::response::{IntoResponse, Json, Response};
use serde_json::json;
use tethys_engine::column::{ColumnSettings, column_from_height};
use tethys_engine::params::{Overrides, WORLD_METRES_PER_BLOCK};
use tethys_engine::world::WorldConfig;
use tethys_engine::{SCHEMA_VERSION, hex};
use tethys_render::cell::{CellError, WorldSource, read_world_cell};
use tethys_render::view::{parse_k, pct};
use tethys_render::world::{BroadHeights, WorldFiles, overview, region_image, resolve_world};
use tethys_render::{RenderOpts, encode_png};

use super::{
    AppState, Failure, Pairs, blocking, engine_failure, f32_json, parse_flag, parse_seed,
    render_failure, split_cell, stages_json, wants_json,
};

/// One world from the cache, with its broad heights loaded.
pub(super) struct Loaded {
    seed: u64,
    key: [u8; 32],
    files: WorldFiles,
    broad: BroadHeights,
}

/// A world query: `seed` (required) and `p.*` overrides that pick the world.
struct WorldQuery {
    seed: u64,
    overrides: Overrides,
    flat: BTreeMap<String, String>,
}

impl WorldQuery {
    /// `seed=..&p.*=..`, overrides sorted by key, for building URLs.
    fn query(&self) -> String {
        let mut q = format!("seed={}", self.seed);
        for (k, v) in &self.flat {
            q.push_str(&format!("&p.{}={}", pct(k), pct(v)));
        }
        q
    }
}

/// Parses `seed` and `p.*`; any other or repeated key is a 400 naming it.
fn parse_world(pairs: Pairs) -> Result<WorldQuery, Failure> {
    let mut seed = None;
    let mut overrides = Overrides::default();
    let mut flat = BTreeMap::new();
    for (key, value) in pairs {
        if key == "seed" {
            if seed.replace(parse_seed(&value)?).is_some() {
                return Err(Failure::bad(key, "query parameter given more than once"));
            }
            continue;
        }
        let Some(path) = key.strip_prefix("p.") else {
            return Err(Failure::bad(key, "unknown query parameter"));
        };
        if flat.contains_key(path) {
            return Err(Failure::bad(key, "query parameter given more than once"));
        }
        overrides.set(path, &value).map_err(|e| {
            let message = e.to_string();
            Failure::bad(e.field, message)
        })?;
        flat.insert(path.to_owned(), value);
    }
    let seed = seed.ok_or_else(|| Failure::bad("seed", "missing required query parameter seed"))?;
    Ok(WorldQuery {
        seed,
        overrides,
        flat,
    })
}

/// The world of `q` from the cache, reusing the last one opened when it matches.
/// Blocking: call inside `spawn_blocking`.
fn load(st: &AppState, q: &WorldQuery) -> Result<Arc<Loaded>, Failure> {
    let config = WorldConfig::resolve(q.seed, &q.overrides).map_err(engine_failure)?;
    let key = config.key();
    let mut slot = st.world.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(w) = slot.as_ref().filter(|w| w.seed == q.seed && w.key == key) {
        return Ok(w.clone());
    }
    let internal = |e: tethys_engine::pipeline::EngineError| Failure::Internal(e.to_string());
    let files = WorldFiles::open(&st.cache, &config.spec, key)
        .map_err(internal)?
        .ok_or_else(|| {
            Failure::bad(
                "seed",
                format!(
                    "world of seed {} is not in the cache: run `tethys world generate --seed {}` \
                     (or open it in the viewer) with the same settings first",
                    q.seed, q.seed
                ),
            )
        })?;
    let broad = files.load_broad_heights().map_err(internal)?;
    let loaded = Arc::new(Loaded {
        seed: q.seed,
        key,
        files,
        broad,
    });
    *slot = Some(loaded.clone());
    Ok(loaded)
}

/// Default render options: layer colours and range, log off, hillshade on.
fn opts(hillshade: bool) -> RenderOpts {
    RenderOpts {
        cmap: None,
        range: None,
        log: false,
        hillshade,
    }
}

fn surface_y(h: f32, s: &ColumnSettings) -> i32 {
    column_from_height(f64::from(h), s).surface_y
}

/// `/world`: the world's size, region progress, Minecraft scale and height range in
/// metres and block y.
pub(super) async fn page(State(st): State<Arc<AppState>>, Query(pairs): Query<Pairs>) -> Response {
    let result = async {
        let q = parse_world(pairs)?;
        blocking(move || {
            let w = load(&st, &q)?;
            let layout = w.files.layout();
            let resolved = resolve_world(&layout, &w.broad, &opts(true)).map_err(render_failure)?;
            let side = layout.regions_per_side;
            let built = (0..side * side)
                .filter(|i| w.files.region_built((i % side, i / side)))
                .count();
            let s = ColumnSettings::default();
            let (lo, hi) = resolved.data_range;
            let query = q.query();
            Ok(json!({
                "schema_version": SCHEMA_VERSION,
                "seed": q.seed.to_string(),
                "overrides_flat": q.flat,
                "world_key": hex(&w.key),
                "playable_blocks": w.files.spec.geometry.playable_blocks,
                "regions_per_side": side,
                "regions_built": built,
                "detail_metres": layout.detail_metres,
                "broad_metres": layout.broad_metres,
                "minecraft": {
                    "metres_per_block": WORLD_METRES_PER_BLOCK,
                    "vertical_m_per_block": s.vertical_m_per_block,
                    "vertical_exaggeration": WORLD_METRES_PER_BLOCK / s.vertical_m_per_block,
                    "sea_level_y": s.sea_level_y,
                    "min_y": s.min_y,
                    "max_y": s.max_y,
                },
                "height": {
                    "metres": [f32_json(lo), f32_json(hi)],
                    "surface_y": [surface_y(lo, &s), surface_y(hi, &s)],
                },
                "map_url": format!("/world/map.png?{query}"),
                "cell_url": format!("/world/cell?{query}&x={{block_x}}&z={{block_z}}"),
            }))
        })
        .await
    }
    .await;
    match result {
        Ok(v) => Json(v).into_response(),
        Err(f) => f.respond(true),
    }
}

/// `/world/cell?seed=..&x=..&z=..`: the values at playable block (x, z), the drawn
/// height with its surface and water block y, then every stored layer there.
pub(super) async fn cell(State(st): State<Arc<AppState>>, Query(pairs): Query<Pairs>) -> Response {
    let result = async {
        let (pairs, x, z) = split_cell(pairs)?;
        let q = parse_world(pairs)?;
        blocking(move || {
            let w = load(&st, &q)?;
            let c =
                read_world_cell(&w.files, &w.broad, (i64::from(x), i64::from(z))).map_err(|e| {
                    match e {
                        CellError::OutOfDomain { axis, message } => Failure::bad(axis, message),
                        CellError::Internal(m) => Failure::Internal(m),
                    }
                })?;
            let column = column_from_height(f64::from(c.height), &ColumnSettings::default());
            let source = match c.source {
                WorldSource::Region((rx, rz)) => json!({ "region": [rx, rz] }),
                WorldSource::Broad => json!("broad"),
            };
            Ok(json!({
                "schema_version": SCHEMA_VERSION,
                "seed": c.seed.to_string(),
                "block_x": c.block_x,
                "block_z": c.block_z,
                "detail": [c.detail.0, c.detail.1],
                "source": source,
                "height_m": f32_json(c.height),
                "surface_y": column.surface_y,
                "water_y": column.water_y,
                "stages": stages_json(&c.stages),
            }))
        })
        .await
    }
    .await;
    match result {
        Ok(v) => Json(v).into_response(),
        Err(f) => f.respond(true),
    }
}

/// `/world/map.png?seed=..[&region=X,Z][&hs=0]`: the whole playable world, or one
/// built region at the detail cell, hillshaded unless `hs=0`. Errors answer JSON
/// or text per `Accept`.
pub(super) async fn map_png(
    State(st): State<Arc<AppState>>,
    headers: HeaderMap,
    Query(pairs): Query<Pairs>,
) -> Response {
    let json = wants_json(&headers);
    let result = async {
        let (mut region, mut hillshade) = (None, true);
        let mut rest = Vec::with_capacity(pairs.len());
        for (key, value) in pairs {
            match key.as_str() {
                "region" => {
                    let (x, z) = parse_k(&value).map_err(|m| Failure::bad("region", m))?;
                    let at = u32::try_from(x).ok().zip(u32::try_from(z).ok());
                    region = Some(at.ok_or_else(|| {
                        Failure::bad(
                            "region",
                            format!("expected X,Z at or above 0, got {value:?}"),
                        )
                    })?);
                }
                "hs" => hillshade = parse_flag("hs", &value)?,
                _ => rest.push((key, value)),
            }
        }
        let q = parse_world(rest)?;
        blocking(move || {
            let w = load(&st, &q)?;
            let layout = w.files.layout();
            let resolved =
                resolve_world(&layout, &w.broad, &opts(hillshade)).map_err(render_failure)?;
            let img = match region {
                None => overview(&layout, &w.broad, u32::MAX, &resolved),
                Some(index) => {
                    let side = layout.regions_per_side;
                    if index.0 >= side || index.1 >= side {
                        return Err(Failure::bad(
                            "region",
                            format!("region must be below {side},{side}"),
                        ));
                    }
                    region_image(&w.files, &layout, &w.broad, index, &resolved)
                        .map_err(engine_failure)?
                        .ok_or_else(|| {
                            Failure::bad(
                                "region",
                                format!(
                                    "region {},{} is not built (or is ocean-only)",
                                    index.0, index.1
                                ),
                            )
                        })?
                }
            };
            let png = encode_png(&img).map_err(render_failure)?;
            Ok(([(header::CONTENT_TYPE, "image/png")], png).into_response())
        })
        .await
    }
    .await;
    result.unwrap_or_else(|f| f.respond(json))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn surface_y_puts_sea_level_at_63_and_5_m_per_block() {
        let s = ColumnSettings::default();
        assert_eq!(surface_y(0.0, &s), 63);
        assert_eq!(surface_y(700.0, &s), 203);
    }

    #[test]
    fn world_query_needs_a_seed_and_rejects_unknown_keys() {
        let pairs = |p: &[(&str, &str)]| -> Pairs {
            p.iter()
                .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
                .collect()
        };
        assert!(parse_world(pairs(&[])).is_err());
        assert!(parse_world(pairs(&[("seed", "5"), ("stage", "relief")])).is_err());
        let q = parse_world(pairs(&[("seed", "5")])).ok().expect("parses");
        assert_eq!(q.query(), "seed=5");
    }
}
