//! `tethys serve`: the local viewer (VWR-02, D-14). One stage layer is shown as a
//! full-domain PNG in a Leaflet `CRS.Simple` map. Every view is a GET URL; the same URL
//! answers JSON for `Accept: application/json`. Rendering goes through `crate::render`
//! exactly as `tethys render` does (DEC-A15), so what is inspected is what is generated.

use std::collections::BTreeMap;
use std::io::Write as _;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};

use axum::Router;
use axum::extract::{Path, Query, Request, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::middleware::{self, Next};
use axum::response::{Html, IntoResponse, Json, Response};
use axum::routing::get;
use serde_json::{Value, json};
use tethys_engine::SCHEMA_VERSION;
use tethys_engine::mapfile::{Header, Layer, LayerData};
use tethys_engine::params::Overrides;
use tethys_engine::pipeline::{EngineError, LayerSpec, Request as GenRequest, Run, generate};

use crate::render::{self, RenderError, RenderOpts, Resolved};

const CSP: &str = "default-src 'self'; img-src 'self' data:; style-src 'self'";
const JS: &str = "text/javascript; charset=utf-8";
const CSS: &str = "text/css; charset=utf-8";

/// The viewer renders with the layer defaults and hillshade on, matching the CLI default.
const VIEW_OPTS: RenderOpts = RenderOpts {
    cmap: None,
    range: None,
    log: false,
    hillshade: true,
};

struct AppState {
    cache: PathBuf,
    port: u16,
    /// Serialises pipeline generation so concurrent requests never race on the cache
    /// (Pitfall 8); the engine writes temp-then-rename underneath.
    gen_lock: Mutex<()>,
}

/// One view parsed from the query string. Stage and layer are validated PIPELINE names.
#[derive(Clone)]
struct ViewQuery {
    seed: u64,
    k: (i32, i32),
    stage: &'static str,
    layer: &'static str,
    overrides: Overrides,
    /// `section.field` -> raw value, sorted by key (the canonical URL order).
    overrides_flat: Vec<(String, String)>,
}

/// A 400: `field` names the offending query key or parameter.
struct BadRequest {
    field: String,
    message: String,
}

enum Failure {
    Bad(BadRequest),
    Internal(String),
}

impl Failure {
    fn bad(field: impl Into<String>, message: impl Into<String>) -> Self {
        Failure::Bad(BadRequest {
            field: field.into(),
            message: message.into(),
        })
    }

    fn respond(self, json: bool) -> Response {
        let (status, body) = match self {
            Failure::Bad(b) => (
                StatusCode::BAD_REQUEST,
                json!({ "error": b.message, "field": b.field }),
            ),
            Failure::Internal(m) => (StatusCode::INTERNAL_SERVER_ERROR, json!({ "error": m })),
        };
        if json {
            (status, Json(body)).into_response()
        } else {
            let text = match body.get("field").and_then(Value::as_str) {
                Some(field) => format!(
                    "bad request ({field}): {}\n",
                    body["error"].as_str().unwrap_or("")
                ),
                None => format!("error: {}\n", body["error"].as_str().unwrap_or("")),
            };
            (status, text).into_response()
        }
    }
}

fn engine_failure(e: EngineError) -> Failure {
    match e {
        EngineError::Param(p) => {
            let message = p.to_string();
            Failure::bad(p.field, message)
        }
        EngineError::UnknownStage { .. } => Failure::bad("stage", e.to_string()),
        other => Failure::Internal(other.to_string()),
    }
}

fn render_failure(e: RenderError) -> Failure {
    match e {
        RenderError::Engine(e) => engine_failure(e),
        RenderError::UnknownStage { .. } => Failure::bad("stage", e.to_string()),
        RenderError::UnknownLayer { .. } => Failure::bad("layer", e.to_string()),
        other => Failure::Internal(other.to_string()),
    }
}

/// Binds 127.0.0.1 only (no bind-address option exists, D-14) and serves until killed.
pub fn run(port: u16, cache: PathBuf) -> Result<(), String> {
    // enable_all: axum's accept-error backoff sleeps, which needs the time driver.
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| format!("cannot start runtime: {e}"))?;
    rt.block_on(async move {
        let listener = tokio::net::TcpListener::bind(("127.0.0.1", port))
            .await
            .map_err(|e| format!("cannot bind 127.0.0.1:{port}: {e}"))?;
        let actual = listener.local_addr().map_err(|e| e.to_string())?.port();
        println!("listening on http://127.0.0.1:{actual}/");
        std::io::stdout().flush().map_err(|e| e.to_string())?;
        let state = Arc::new(AppState {
            cache,
            port: actual,
            gen_lock: Mutex::new(()),
        });
        let app = Router::new()
            .route("/", get(page))
            .route("/map.png", get(map_png))
            .route("/assets/{name}", get(asset))
            .fallback(not_found)
            .layer(middleware::from_fn_with_state(state.clone(), guard))
            .with_state(state);
        axum::serve(listener, app)
            .await
            .map_err(|e| format!("server error: {e}"))
    })
}

/// Exactly one Host header equal to `127.0.0.1:{port}` or `localhost:{port}`
/// (DNS-rebinding guard, T-01-15).
fn host_ok(headers: &HeaderMap, port: u16) -> bool {
    let mut hosts = headers.get_all(header::HOST).iter();
    match (hosts.next(), hosts.next()) {
        (Some(v), None) => v
            .to_str()
            .is_ok_and(|h| h == format!("127.0.0.1:{port}") || h == format!("localhost:{port}")),
        _ => false,
    }
}

/// Rejects foreign Hosts with 421 and adds the security headers to every response.
async fn guard(State(st): State<Arc<AppState>>, req: Request, next: Next) -> Response {
    let mut resp = if host_ok(req.headers(), st.port) {
        next.run(req).await
    } else {
        (
            StatusCode::MISDIRECTED_REQUEST,
            format!(
                "misdirected request: Host must be 127.0.0.1:{0} or localhost:{0}\n",
                st.port
            ),
        )
            .into_response()
    };
    let h = resp.headers_mut();
    h.insert(
        header::CONTENT_SECURITY_POLICY,
        HeaderValue::from_static(CSP),
    );
    h.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    h.insert(header::VARY, HeaderValue::from_static("Accept, HX-Request"));
    resp
}

/// JSON only when asked for explicitly; htmx sends no Accept header (Pitfall 11).
fn wants_json(headers: &HeaderMap) -> bool {
    headers
        .get(header::ACCEPT)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|a| a.contains("application/json"))
}

/// Strict decimal u64: digits only, no sign or whitespace.
fn parse_seed(s: &str) -> Result<u64, Failure> {
    if s.is_empty() || !s.bytes().all(|b| b.is_ascii_digit()) {
        return Err(Failure::bad(
            "seed",
            format!("expected a decimal u64, got {s:?}"),
        ));
    }
    s.parse::<u64>()
        .map_err(|e| Failure::bad("seed", format!("bad seed {s:?}: {e}")))
}

/// Parses the view query: defaults seed 1, k 0,0, stage relief and the stage's first
/// layer (relief/height); unknown or repeated keys are 400s naming the key.
fn parse_view(pairs: Vec<(String, String)>) -> Result<ViewQuery, Failure> {
    let mut seen = std::collections::BTreeSet::new();
    let mut seed = 1;
    let mut k = (0, 0);
    let mut stage = None;
    let mut layer = None;
    let mut overrides = Overrides::default();
    let mut flat = BTreeMap::new();
    for (key, value) in pairs {
        if !seen.insert(key.clone()) {
            return Err(Failure::bad(key, "query parameter given more than once"));
        }
        match key.as_str() {
            "seed" => seed = parse_seed(&value)?,
            "k" => k = crate::parse_k(&value).map_err(|m| Failure::bad("k", m))?,
            "stage" => stage = Some(value),
            "layer" => layer = Some(value),
            _ => {
                let Some(path) = key.strip_prefix("p.") else {
                    return Err(Failure::bad(key, "unknown query parameter"));
                };
                overrides.set(path, &value).map_err(|e| {
                    let message = e.to_string();
                    Failure::bad(e.field, message)
                })?;
                flat.insert(path.to_owned(), value);
            }
        }
    }
    let stage_name = stage.as_deref().unwrap_or("relief");
    let first_layer = |name: &str| {
        tethys_engine::stages::find(name)
            .and_then(|s| s.outputs().first())
            .map_or("", |l| l.name)
    };
    let layer_name = layer.unwrap_or_else(|| first_layer(stage_name).to_owned());
    let (s, spec) = render::find_layer(stage_name, &layer_name).map_err(render_failure)?;
    Ok(ViewQuery {
        seed,
        k,
        stage: s.name(),
        layer: spec.name,
        overrides,
        overrides_flat: flat.into_iter().collect(),
    })
}

/// Percent-encodes like JavaScript's `encodeURIComponent`, but keeps `,` literal so
/// `k=-1,0` stays readable. app.js mirrors this.
fn pct(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b"-_.!~*'(),".contains(&b) {
            out.push(char::from(b));
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// seed, k, stage, layer, then `p.*` pairs sorted by key. app.js mirrors this order.
fn canonical_query(q: &ViewQuery) -> String {
    let mut parts = vec![
        format!("seed={}", q.seed),
        format!("k={},{}", q.k.0, q.k.1),
        format!("stage={}", q.stage),
        format!("layer={}", q.layer),
    ];
    for (key, value) in &q.overrides_flat {
        parts.push(format!("p.{}={}", pct(key), pct(value)));
    }
    parts.join("&")
}

fn html_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            c => out.push(c),
        }
    }
    out
}

struct View {
    run: Run,
    header: Header,
    layer: Layer,
    spec: &'static LayerSpec,
    resolved: Resolved,
}

/// Generates (or finds cached) the whole pipeline under the generation lock, then loads
/// and resolves the requested layer. Blocking: call inside `spawn_blocking`.
fn load_view(st: &AppState, q: &ViewQuery) -> Result<View, Failure> {
    let run = {
        let _guard = st.gen_lock.lock().unwrap_or_else(PoisonError::into_inner);
        generate(&GenRequest {
            seed: q.seed,
            k: q.k,
            overrides: &q.overrides,
            out_dir: &st.cache,
            through: None,
            no_cache: false,
        })
        .map_err(engine_failure)?
    };
    let (header, layer, spec) =
        render::load_layer(&run, q.stage, q.layer).map_err(render_failure)?;
    let resolved = render::resolve(spec, &layer.data, &VIEW_OPTS).map_err(render_failure)?;
    Ok(View {
        run,
        header,
        layer,
        spec,
        resolved,
    })
}

async fn blocking<T: Send + 'static>(
    f: impl FnOnce() -> Result<T, Failure> + Send + 'static,
) -> Result<T, Failure> {
    tokio::task::spawn_blocking(f)
        .await
        .map_err(|e| Failure::Internal(format!("generation task failed: {e}")))?
}

/// The page state and JSON twin of `/`.
fn twin(q: &ViewQuery, view: &View) -> Value {
    let query = canonical_query(q);
    let map_url = format!("/map.png?{query}");
    let sidecar = render::sidecar(
        &view.run,
        &view.header,
        view.spec,
        &view.resolved,
        &map_url,
        false,
    );
    let overrides: serde_json::Map<String, Value> = q
        .overrides_flat
        .iter()
        .map(|(k, v)| (k.clone(), Value::from(v.as_str())))
        .collect();
    json!({
        "schema_version": SCHEMA_VERSION,
        "seed": q.seed.to_string(),
        "k": [q.k.0, q.k.1],
        "stage": q.stage,
        "layer": q.layer,
        "overrides": overrides,
        "overrides_flat": q.overrides_flat,
        "param_hash": sidecar["param_hash"],
        "cache_key": sidecar["cache_key"],
        "width": view.header.width,
        "height": view.header.height,
        "metres_per_cell": view.header.metres_per_cell,
        "map_url": map_url,
        "page_url": format!("/?{query}"),
        "catalogue": crate::layers_json(),
        "sidecar": sidecar,
    })
}

fn page_html(q: &ViewQuery, state: &Value) -> String {
    // The state sits in a non-executed script element; escaping < > & keeps any value
    // from closing it (T-01-19).
    let state_json = state
        .to_string()
        .replace('<', "\\u003c")
        .replace('>', "\\u003e")
        .replace('&', "\\u0026");
    let title = html_escape(&format!(
        "Tethys {}/{} seed {} k {},{}",
        q.stage, q.layer, q.seed, q.k.0, q.k.1
    ));
    format!(
        "<!doctype html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\">\n\
         <title>{title}</title>\n\
         <link rel=\"stylesheet\" href=\"/assets/leaflet.css\">\n\
         <link rel=\"stylesheet\" href=\"/assets/app.css\">\n\
         </head>\n<body>\n<div id=\"map\"></div>\n<div id=\"panel\"></div>\n\
         <script type=\"application/json\" id=\"state\">{state_json}</script>\n\
         <script src=\"/assets/leaflet.js\"></script>\n\
         <script src=\"/assets/app.js\"></script>\n</body>\n</html>\n"
    )
}

async fn page(
    State(st): State<Arc<AppState>>,
    headers: HeaderMap,
    Query(pairs): Query<Vec<(String, String)>>,
) -> Response {
    let json = wants_json(&headers);
    let result = async {
        let q = parse_view(pairs)?;
        let q2 = q.clone();
        let state = blocking(move || load_view(&st, &q2).map(|view| twin(&q2, &view))).await?;
        Ok::<_, Failure>(if json {
            Json(state).into_response()
        } else {
            Html(page_html(&q, &state)).into_response()
        })
    }
    .await;
    result.unwrap_or_else(|f| f.respond(json))
}

/// The bare map: one pixel per cell, no legend, so Leaflet bounds map cells exactly.
fn map_body(st: &AppState, q: &ViewQuery, json: bool) -> Result<Response, Failure> {
    let view = load_view(st, q)?;
    if json {
        let map_url = format!("/map.png?{}", canonical_query(q));
        let sidecar = render::sidecar(
            &view.run,
            &view.header,
            view.spec,
            &view.resolved,
            &map_url,
            false,
        );
        return Ok(Json(sidecar).into_response());
    }
    // note: same relief/height hillshade glue as main.rs run_render (two uses, kept
    // separate deliberately); both call render::hillshade.
    let (hh, height, _) =
        render::load_layer(&view.run, "relief", "height").map_err(render_failure)?;
    let LayerData::F32(values) = &height.data else {
        return Err(Failure::Internal(
            "relief/height is not an f32 layer".to_owned(),
        ));
    };
    if (hh.width, hh.height) != (view.header.width, view.header.height) {
        return Err(Failure::Internal(
            "relief/height dimensions differ from the rendered layer".to_owned(),
        ));
    }
    let shade = render::hillshade(values, hh.width, hh.height, hh.metres_per_cell);
    let img = render::render_layer(
        &view.layer.data,
        view.header.width,
        view.header.height,
        &view.resolved,
        Some(&shade),
    );
    let png = render::encode_png(&img).map_err(render_failure)?;
    Ok(([(header::CONTENT_TYPE, "image/png")], png).into_response())
}

async fn map_png(
    State(st): State<Arc<AppState>>,
    headers: HeaderMap,
    Query(pairs): Query<Vec<(String, String)>>,
) -> Response {
    let json = wants_json(&headers);
    let result = async {
        let q = parse_view(pairs)?;
        blocking(move || map_body(&st, &q, json)).await
    }
    .await;
    result.unwrap_or_else(|f| f.respond(json))
}

/// Fixed list of embedded assets; the filesystem is never consulted (T-01-18).
async fn asset(Path(name): Path<String>) -> Response {
    let (body, content_type): (&'static [u8], &str) = match name.as_str() {
        "leaflet.js" => (include_bytes!("../assets/leaflet.js"), JS),
        "leaflet.css" => (include_bytes!("../assets/leaflet.css"), CSS),
        "app.js" => (include_bytes!("../assets/app.js"), JS),
        "app.css" => (include_bytes!("../assets/app.css"), CSS),
        _ => return not_found().await,
    };
    ([(header::CONTENT_TYPE, content_type)], body).into_response()
}

async fn not_found() -> Response {
    (StatusCode::NOT_FOUND, "not found\n").into_response()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn html_escape_covers_the_five_characters() {
        assert_eq!(
            html_escape(r#"<a href="x">'&'</a>"#),
            "&lt;a href=&quot;x&quot;&gt;&#39;&amp;&#39;&lt;/a&gt;"
        );
    }

    #[test]
    fn pct_matches_encode_uri_component_except_comma() {
        assert_eq!(pct("a b+c/é,-_.!~*'()"), "a%20b%2Bc%2F%C3%A9,-_.!~*'()");
    }
}
