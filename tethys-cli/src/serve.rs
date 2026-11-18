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
use tethys_engine::continent::BLOCKS_PER_CELL;
use tethys_engine::mapfile::{self, Header, Layer, LayerData};
use tethys_engine::params::Overrides;
use tethys_engine::pipeline::{EngineError, LayerSpec, Request as GenRequest, Run, generate};
use tethys_engine::stages::PIPELINE;
use tethys_engine::{SCHEMA_VERSION, hex};

use tethys_render::{self as render, Cmap, RenderError, RenderOpts, Resolved};

const CSP: &str = "default-src 'self'; img-src 'self' data:; style-src 'self'";
const JS: &str = "text/javascript; charset=utf-8";
const CSS: &str = "text/css; charset=utf-8";
/// htmx never evaluates strings or runs scripts from swapped content, and injects no
/// inline indicator styles (which the CSP would refuse anyway; T-01-22).
const HTMX_CONFIG: &str =
    r#"{"allowEval":false,"allowScriptTags":false,"includeIndicatorStyles":false}"#;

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
    /// Requested render options (`cmap`, `min`/`max`, `log`, `hs`); `None` and the
    /// defaults (log off, hillshade on) match `tethys render`.
    render: RenderOpts,
}

/// Decoded query-string pairs, in request order.
type Pairs = Vec<(String, String)>;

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
        RenderError::LogNotAllowed(_) => Failure::bad("log", e.to_string()),
        RenderError::BadRange(_) => Failure::bad("min", e.to_string()),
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
            .route("/legend.png", get(legend_png))
            .route("/cell", get(cell))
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

/// False when the browser marks the request as coming from another site, so a page
/// the user visits cannot drive generation (and cache growth) here. `Sec-Fetch-Site`
/// must be `same-origin` or `none` (typed URL, bookmark) when present; `Origin`, when
/// present, must be this server. Non-browser clients send neither and pass.
fn same_origin(headers: &HeaderMap, port: u16) -> bool {
    if headers
        .get("sec-fetch-site")
        .is_some_and(|site| site != "same-origin" && site != "none")
    {
        return false;
    }
    headers.get(header::ORIGIN).is_none_or(|o| {
        o.to_str().is_ok_and(|o| {
            o == format!("http://127.0.0.1:{port}") || o == format!("http://localhost:{port}")
        })
    })
}

/// Rejects foreign Hosts with 421 and cross-site requests with 403, and adds the
/// security headers to every response.
async fn guard(State(st): State<Arc<AppState>>, req: Request, next: Next) -> Response {
    let mut resp = if !host_ok(req.headers(), st.port) {
        (
            StatusCode::MISDIRECTED_REQUEST,
            format!(
                "misdirected request: Host must be 127.0.0.1:{0} or localhost:{0}\n",
                st.port
            ),
        )
            .into_response()
    } else if !same_origin(req.headers(), st.port) {
        (
            StatusCode::FORBIDDEN,
            "forbidden: cross-site requests are refused\n",
        )
            .into_response()
    } else {
        next.run(req).await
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

/// A finite f32 for the range key `name` (`min` or `max`).
fn parse_finite(name: &str, s: &str) -> Result<f32, Failure> {
    match s.parse::<f32>() {
        Ok(v) if v.is_finite() => Ok(v),
        _ => Err(Failure::bad(
            name,
            format!("expected a finite number, got {s:?}"),
        )),
    }
}

/// `0` or `1` for the switch key `name` (`log` or `hs`).
fn parse_flag(name: &str, s: &str) -> Result<bool, Failure> {
    match s {
        "0" => Ok(false),
        "1" => Ok(true),
        _ => Err(Failure::bad(name, format!("expected 0 or 1, got {s:?}"))),
    }
}

/// Parses the view query: defaults seed 1, k 0,0, stage relief and the stage's first
/// layer (relief/height), layer-default colours and range, log off, hillshade on;
/// unknown or repeated keys are 400s naming the key.
fn parse_view(pairs: Vec<(String, String)>) -> Result<ViewQuery, Failure> {
    let mut seen = std::collections::BTreeSet::new();
    let mut seed = 1;
    let mut k = (0, 0);
    let mut stage = None;
    let mut layer = None;
    let mut overrides = Overrides::default();
    let mut flat = BTreeMap::new();
    let mut render = RenderOpts {
        cmap: None,
        range: None,
        log: false,
        hillshade: true,
    };
    let (mut min, mut max) = (None, None);
    for (key, value) in pairs {
        if !seen.insert(key.clone()) {
            return Err(Failure::bad(key, "query parameter given more than once"));
        }
        match key.as_str() {
            "seed" => seed = parse_seed(&value)?,
            "k" => k = crate::parse_k(&value).map_err(|m| Failure::bad("k", m))?,
            "stage" => stage = Some(value),
            "layer" => layer = Some(value),
            "cmap" => {
                render.cmap = Some(Cmap::parse(&value).ok_or_else(|| {
                    Failure::bad(
                        "cmap",
                        format!("unknown colour map {value:?}; valid: viridis, vik, categorical"),
                    )
                })?);
            }
            "min" => min = Some(parse_finite("min", &value)?),
            "max" => max = Some(parse_finite("max", &value)?),
            "log" => render.log = parse_flag("log", &value)?,
            "hs" => render.hillshade = parse_flag("hs", &value)?,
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
    render.range = match (min, max) {
        (Some(lo), Some(hi)) => Some((lo, hi)),
        (None, None) => None,
        (Some(_), None) => return Err(Failure::bad("max", "min given without max")),
        (None, Some(_)) => return Err(Failure::bad("min", "max given without min")),
    };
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
        render,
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

/// seed, k, stage, layer, cmap, min, max, log, hs, then `p.*` pairs sorted by key.
/// Render keys appear only when they differ from the default (cmap and the range when
/// set, log only when on, hs only when off). app.js mirrors this order.
fn canonical_query(q: &ViewQuery) -> String {
    let mut parts = vec![
        format!("seed={}", q.seed),
        format!("k={},{}", q.k.0, q.k.1),
        format!("stage={}", q.stage),
        format!("layer={}", q.layer),
    ];
    if let Some(cmap) = q.render.cmap {
        parts.push(format!("cmap={}", cmap.as_str()));
    }
    if let Some((lo, hi)) = q.render.range {
        parts.push(format!("min={lo}"));
        parts.push(format!("max={hi}"));
    }
    if q.render.log {
        parts.push("log=1".to_owned());
    }
    if !q.render.hillshade {
        parts.push("hs=0".to_owned());
    }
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

/// Generates (or finds cached) the whole pipeline under the generation lock.
/// Blocking: call inside `spawn_blocking`.
fn generate_run(st: &AppState, q: &ViewQuery) -> Result<Run, Failure> {
    let _guard = st.gen_lock.lock().unwrap_or_else(PoisonError::into_inner);
    generate(&GenRequest {
        seed: q.seed,
        k: q.k,
        overrides: &q.overrides,
        out_dir: &st.cache,
        through: None,
        no_cache: false,
    })
    .map_err(engine_failure)
}

/// Generates the pipeline, then loads and resolves the requested layer. Blocking.
fn load_view(st: &AppState, q: &ViewQuery) -> Result<View, Failure> {
    let run = generate_run(st, q)?;
    let (header, layer, spec) =
        render::load_layer(&run, q.stage, q.layer).map_err(render_failure)?;
    let resolved = render::resolve(spec, &layer.data, &q.render).map_err(render_failure)?;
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
        "legend_url": format!("/legend.png?{query}"),
        "page_url": format!("/?{query}"),
        "render": {
            "colour_map": view.resolved.cmap.as_str(),
            "range": [view.resolved.range.0, view.resolved.range.1],
            "log": view.resolved.log,
            "hillshade": view.resolved.hillshade,
        },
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
         <meta name=\"htmx-config\" content='{HTMX_CONFIG}'>\n\
         <link rel=\"stylesheet\" href=\"/assets/leaflet.css\">\n\
         <link rel=\"stylesheet\" href=\"/assets/app.css\">\n\
         </head>\n<body>\n<div id=\"map\"></div>\n\
         <div id=\"panel\"><div id=\"controls\"></div><div id=\"inspector\"></div></div>\n\
         <script type=\"application/json\" id=\"state\">{state_json}</script>\n\
         <script src=\"/assets/leaflet.js\"></script>\n\
         <script src=\"/assets/htmx.min.js\"></script>\n\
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
    let shade = if view.resolved.hillshade {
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
        Some(render::hillshade(
            values,
            hh.width,
            hh.height,
            hh.metres_per_cell,
        ))
    } else {
        None
    };
    let img = render::render_layer(
        &view.layer.data,
        view.header.width,
        view.header.height,
        &view.resolved,
        shade.as_deref(),
    );
    let png = render::encode_png(&img).map_err(render_failure)?;
    Ok(([(header::CONTENT_TYPE, "image/png")], png).into_response())
}

/// The legend strip for the view, as tall as the map, from the same `render::legend`
/// the CLI burns in; kept as its own image so map pixels stay one per cell (D-13).
fn legend_body(st: &AppState, q: &ViewQuery, json: bool) -> Result<Response, Failure> {
    let view = load_view(st, q)?;
    if json {
        let legend_url = format!("/legend.png?{}", canonical_query(q));
        let sidecar = render::sidecar(
            &view.run,
            &view.header,
            view.spec,
            &view.resolved,
            &legend_url,
            true,
        );
        return Ok(Json(sidecar).into_response());
    }
    let img = render::legend(
        &view.resolved,
        view.spec,
        q.stage,
        view.header.metres_per_cell,
        view.header.height,
    );
    let png = render::encode_png(&img).map_err(render_failure)?;
    Ok(([(header::CONTENT_TYPE, "image/png")], png).into_response())
}

/// Parses the view and runs one image body (`map_body` or `legend_body`) off the
/// async runtime; errors answer JSON or text per `Accept`.
async fn image_route(
    st: Arc<AppState>,
    headers: &HeaderMap,
    pairs: Pairs,
    body: fn(&AppState, &ViewQuery, bool) -> Result<Response, Failure>,
) -> Response {
    let json = wants_json(headers);
    let result = async {
        let q = parse_view(pairs)?;
        blocking(move || body(&st, &q, json)).await
    }
    .await;
    result.unwrap_or_else(|f| f.respond(json))
}

async fn map_png(
    State(st): State<Arc<AppState>>,
    headers: HeaderMap,
    Query(pairs): Query<Pairs>,
) -> Response {
    image_route(st, &headers, pairs, map_body).await
}

async fn legend_png(
    State(st): State<Arc<AppState>>,
    headers: HeaderMap,
    Query(pairs): Query<Pairs>,
) -> Response {
    image_route(st, &headers, pairs, legend_body).await
}

/// htmx marks its requests with `HX-Request: true` (Pitfall 11).
fn is_htmx(headers: &HeaderMap) -> bool {
    headers.get("hx-request").is_some_and(|v| v == "true")
}

/// Strict u32 cell index for the `/cell` key `name` (`x` or `z`).
fn parse_coord(name: &str, value: Option<String>) -> Result<u32, Failure> {
    let Some(s) = value else {
        return Err(Failure::bad(
            name,
            format!("missing required query parameter {name}"),
        ));
    };
    if s.is_empty() || !s.bytes().all(|b| b.is_ascii_digit()) {
        return Err(Failure::bad(
            name,
            format!("expected a non-negative integer cell index, got {s:?}"),
        ));
    }
    s.parse::<u32>()
        .map_err(|e| Failure::bad(name, format!("bad {name} {s:?}: {e}")))
}

/// Splits the required `x` and `z` keys off a `/cell` query; the rest is the view.
fn split_cell(pairs: Pairs) -> Result<(Pairs, u32, u32), Failure> {
    let mut x = None;
    let mut z = None;
    let mut rest = Vec::with_capacity(pairs.len());
    for (key, value) in pairs {
        let slot = match key.as_str() {
            "x" => &mut x,
            "z" => &mut z,
            _ => {
                rest.push((key, value));
                continue;
            }
        };
        if slot.replace(value).is_some() {
            return Err(Failure::bad(key, "query parameter given more than once"));
        }
    }
    Ok((rest, parse_coord("x", x)?, parse_coord("z", z)?))
}

/// An f32 as the shortest decimal that reads back to the same f32, so JSON shows
/// `123.4` rather than the widened `123.40000152587891`.
fn f32_json(v: f32) -> Value {
    format!("{v}")
        .parse::<f64>()
        .ok()
        .and_then(serde_json::Number::from_f64)
        .map_or(Value::Null, Value::Number)
}

/// The values of cell (x, z) in every layer of every stage, read from the stage map
/// files this run produced (DEC-A15): stages in PIPELINE order, layers in declared
/// output order.
fn cell_json(run: &Run, q: &ViewQuery, x: u32, z: u32) -> Result<Value, Failure> {
    let c = &run.continent;
    if x >= c.width_cells {
        return Err(Failure::bad(
            "x",
            format!("x {x} is outside the domain; valid 0..{}", c.width_cells),
        ));
    }
    if z >= c.height_cells {
        return Err(Failure::bad(
            "z",
            format!("z {z} is outside the domain; valid 0..{}", c.height_cells),
        ));
    }
    let index = usize::try_from(u64::from(z) * u64::from(c.width_cells) + u64::from(x))
        .map_err(|e| Failure::Internal(e.to_string()))?;
    let mut stages = Vec::with_capacity(PIPELINE.len());
    for stage in PIPELINE {
        let Some(record) = run.stages.iter().find(|r| r.name == stage.name()) else {
            return Err(Failure::Internal(format!(
                "stage {} was not generated in this run",
                stage.name()
            )));
        };
        let file = mapfile::read(&record.path).map_err(|e| engine_failure(e.into()))?;
        if (file.header.width, file.header.height) != (c.width_cells, c.height_cells) {
            return Err(Failure::Internal(format!(
                "stage {} dimensions differ from the continent",
                stage.name()
            )));
        }
        let mut layers = Vec::with_capacity(stage.outputs().len());
        for spec in stage.outputs() {
            let value = file
                .layers
                .iter()
                .find(|l| l.name == spec.name)
                .and_then(|l| match &l.data {
                    LayerData::F32(v) => v.get(index).map(|&v| f32_json(v)),
                    LayerData::U8(v) => v.get(index).map(|&b| Value::from(b)),
                });
            let Some(value) = value else {
                return Err(Failure::Internal(format!(
                    "map file for {} lacks layer {} at cell ({x}, {z})",
                    stage.name(),
                    spec.name
                )));
            };
            layers.push(json!({ "name": spec.name, "units": spec.units, "value": value }));
        }
        stages.push(json!({
            "stage": stage.name(),
            "code_version": file.header.stage_code_version,
            "cache_key": hex(&record.cache_key),
            "layers": layers,
        }));
    }
    // Block coordinates of the cell centre.
    let block_x = c.origin_x + i64::from(x) * BLOCKS_PER_CELL + BLOCKS_PER_CELL / 2;
    let block_z = c.origin_z + i64::from(z) * BLOCKS_PER_CELL + BLOCKS_PER_CELL / 2;
    Ok(json!({
        "schema_version": SCHEMA_VERSION,
        "seed": q.seed.to_string(),
        "k": [q.k.0, q.k.1],
        "x": x,
        "z": z,
        "block_x": block_x,
        "block_z": block_z,
        "stages": stages,
    }))
}

/// The inspector table, built from the `/cell` JSON so HTML and JSON list the same
/// values in the same order. Every interpolated string is escaped (T-01-21).
fn cell_table(cell: &Value) -> String {
    let mut out = format!(
        "<table class=\"cell\">\n<caption>cell ({}, {}), block ({}, {})</caption>\n\
         <thead><tr><th>stage</th><th>layer</th><th>value</th><th>units</th></tr></thead>\n\
         <tbody>\n",
        html_escape(&cell["x"].to_string()),
        html_escape(&cell["z"].to_string()),
        html_escape(&cell["block_x"].to_string()),
        html_escape(&cell["block_z"].to_string()),
    );
    let text = |v: &Value| html_escape(v.as_str().unwrap_or(""));
    for stage in cell["stages"].as_array().into_iter().flatten() {
        for layer in stage["layers"].as_array().into_iter().flatten() {
            out.push_str(&format!(
                "<tr><td>{}</td><td>{}</td><td class=\"num\">{}</td><td>{}</td></tr>\n",
                text(&stage["stage"]),
                text(&layer["name"]),
                html_escape(&layer["value"].to_string()),
                text(&layer["units"]),
            ));
        }
    }
    out.push_str("</tbody>\n</table>\n");
    out
}

/// `/cell` opened directly (no htmx, no JSON): a minimal standalone page.
fn cell_page(cell: &Value) -> String {
    let title = html_escape(&format!(
        "Tethys cell ({}, {}) seed {}",
        cell["x"],
        cell["z"],
        cell["seed"].as_str().unwrap_or("")
    ));
    format!(
        "<!doctype html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\">\n\
         <title>{title}</title>\n\
         <link rel=\"stylesheet\" href=\"/assets/app.css\">\n\
         </head>\n<body class=\"cell-page\">\n{}</body>\n</html>\n",
        cell_table(cell)
    )
}

/// VWR-04: one cell's values at every stage, as JSON, an htmx fragment or a page.
async fn cell(
    State(st): State<Arc<AppState>>,
    headers: HeaderMap,
    Query(pairs): Query<Vec<(String, String)>>,
) -> Response {
    let json = wants_json(&headers);
    let htmx = is_htmx(&headers);
    let result = async {
        let (pairs, x, z) = split_cell(pairs)?;
        let q = parse_view(pairs)?;
        let value = blocking(move || cell_json(&generate_run(&st, &q)?, &q, x, z)).await?;
        Ok::<_, Failure>(if json {
            Json(value).into_response()
        } else if htmx {
            Html(cell_table(&value)).into_response()
        } else {
            Html(cell_page(&value)).into_response()
        })
    }
    .await;
    result.unwrap_or_else(|f| f.respond(json))
}

/// Fixed list of embedded assets; the filesystem is never consulted (T-01-18).
async fn asset(Path(name): Path<String>) -> Response {
    let (body, content_type): (&'static [u8], &str) = match name.as_str() {
        "leaflet.js" => (include_bytes!("../assets/leaflet.js"), JS),
        "leaflet.css" => (include_bytes!("../assets/leaflet.css"), CSS),
        "htmx.min.js" => (include_bytes!("../assets/htmx.min.js"), JS),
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
