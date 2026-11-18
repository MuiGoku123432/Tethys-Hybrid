//! VWR-02 contract for `tethys serve`, exercised through the real binary over a raw
//! `TcpStream` client: page HTML, JSON twin, bare map PNG, Host allow-list, headers,
//! query validation and serialised generation.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdout, Command, Stdio};

use serde_json::Value;

/// Pins the continent to 4096 blocks, inside the default size range (D-17).
const SIZE_4096: &str = "p.world.size_min_blocks=4096&p.world.size_max_blocks=4096";

const CSP: &str = "default-src 'self'; img-src 'self' data:; style-src 'self'";

/// A running `tethys serve --port 0`, killed on drop.
struct Server {
    child: Child,
    _stdout: BufReader<ChildStdout>,
    port: u16,
    cache: PathBuf,
}

impl Server {
    fn start(name: &str) -> Server {
        let cache = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("serve-{name}"));
        if cache.exists() {
            std::fs::remove_dir_all(&cache).expect("clear cache dir");
        }
        let mut child = Command::new(env!("CARGO_BIN_EXE_tethys"))
            .args(["serve", "--port", "0", "--cache"])
            .arg(&cache)
            .stdout(Stdio::piped())
            .spawn()
            .expect("spawn tethys serve");
        let mut stdout = BufReader::new(child.stdout.take().expect("stdout"));
        let mut line = String::new();
        stdout.read_line(&mut line).expect("read listening line");
        let port = line
            .trim()
            .strip_prefix("listening on http://127.0.0.1:")
            .and_then(|rest| rest.strip_suffix('/'))
            .and_then(|p| p.parse().ok())
            .unwrap_or_else(|| panic!("unexpected first line {line:?}"));
        Server {
            child,
            _stdout: stdout,
            port,
            cache,
        }
    }

    fn host(&self) -> String {
        format!("127.0.0.1:{}", self.port)
    }

    fn get(&self, target: &str, extra: &[(&str, &str)]) -> Resp {
        get_with_host(self.port, &self.host(), target, extra)
    }

    fn get_json(&self, target: &str) -> Resp {
        self.get(target, &[("Accept", "application/json")])
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

struct Resp {
    status: u16,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

impl Resp {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, v)| v.as_str())
    }

    fn json(&self) -> Value {
        serde_json::from_slice(&self.body).unwrap_or_else(|e| {
            panic!(
                "body is not JSON ({e}): {}",
                String::from_utf8_lossy(&self.body)
            )
        })
    }

    fn text(&self) -> String {
        String::from_utf8_lossy(&self.body).into_owned()
    }
}

/// One HTTP/1.1 GET with `Connection: close`; asserts the body length equals
/// Content-Length.
fn get_with_host(port: u16, host: &str, target: &str, extra: &[(&str, &str)]) -> Resp {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).expect("connect");
    let mut req = format!("GET {target} HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n");
    for (name, value) in extra {
        req.push_str(&format!("{name}: {value}\r\n"));
    }
    req.push_str("\r\n");
    stream.write_all(req.as_bytes()).expect("send request");
    let mut raw = Vec::new();
    stream.read_to_end(&mut raw).expect("read response");
    let split = raw
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .expect("header terminator");
    let head = String::from_utf8(raw[..split].to_vec()).expect("ascii head");
    let body = raw[split + 4..].to_vec();
    let mut lines = head.split("\r\n");
    let status = lines
        .next()
        .and_then(|l| l.split(' ').nth(1))
        .and_then(|s| s.parse().ok())
        .expect("status line");
    let headers: Vec<(String, String)> = lines
        .filter_map(|l| l.split_once(':'))
        .map(|(n, v)| (n.trim().to_ascii_lowercase(), v.trim().to_owned()))
        .collect();
    let resp = Resp {
        status,
        headers,
        body,
    };
    let length: usize = resp
        .header("content-length")
        .and_then(|v| v.parse().ok())
        .expect("content-length header");
    assert_eq!(resp.body.len(), length, "body length vs Content-Length");
    resp
}

fn png_size(bytes: &[u8]) -> (u32, u32) {
    let decoder = png::Decoder::new(std::io::Cursor::new(bytes));
    let reader = decoder.read_info().expect("valid PNG");
    let info = reader.info();
    (info.width, info.height)
}

#[test]
fn page_is_html_with_map_div_and_csp() {
    let server = Server::start("page");
    let resp = server.get(&format!("/?seed=42&{SIZE_4096}"), &[]);
    assert_eq!(resp.status, 200, "{}", resp.text());
    assert!(
        resp.header("content-type")
            .is_some_and(|v| v.starts_with("text/html")),
        "content-type {:?}",
        resp.header("content-type")
    );
    let html = resp.text();
    assert!(html.starts_with("<!doctype html>"));
    assert!(html.contains(r#"id="map""#));
    assert!(html.contains(r#"<script src="/assets/app.js"></script>"#));
    assert_eq!(resp.header("content-security-policy"), Some(CSP));
    assert_eq!(resp.header("x-content-type-options"), Some("nosniff"));
}

#[test]
fn json_twin_has_string_seed_and_dimensions() {
    let server = Server::start("twin");
    let resp = server.get_json(&format!("/?seed=42&{SIZE_4096}"));
    assert_eq!(resp.status, 200, "{}", resp.text());
    assert!(
        resp.header("content-type")
            .is_some_and(|v| v.starts_with("application/json"))
    );
    let twin = resp.json();
    assert_eq!(twin["seed"], "42");
    assert_eq!(twin["stage"], "relief");
    assert_eq!(twin["layer"], "height");
    assert!(twin["width"].as_u64().is_some_and(|w| w > 0));
    assert!(twin["height"].as_u64().is_some_and(|h| h > 0));
    for key in [
        "schema_version",
        "k",
        "overrides",
        "param_hash",
        "cache_key",
        "metres_per_cell",
        "map_url",
        "page_url",
        "catalogue",
        "sidecar",
    ] {
        assert!(twin.get(key).is_some(), "twin lacks {key}");
    }
}

#[test]
fn map_png_matches_twin_dimensions_and_has_json_sidecar() {
    let server = Server::start("map");
    let twin = server.get_json(&format!("/?seed=42&{SIZE_4096}")).json();
    let map_url = twin["map_url"].as_str().expect("map_url");
    let resp = server.get(map_url, &[]);
    assert_eq!(resp.status, 200, "{}", resp.text());
    assert_eq!(resp.header("content-type"), Some("image/png"));
    let size = png_size(&resp.body);
    assert_eq!(
        (u64::from(size.0), u64::from(size.1)),
        (
            twin["width"].as_u64().unwrap(),
            twin["height"].as_u64().unwrap()
        )
    );
    let sidecar = server.get_json(map_url).json();
    assert_eq!(sidecar["legend"], false);
    assert_eq!(sidecar["cache_key"], twin["cache_key"]);
}

#[test]
fn foreign_host_or_wrong_port_gets_421() {
    let server = Server::start("host");
    for host in [
        format!("evil.example:{}", server.port),
        format!("127.0.0.1:{}", server.port + 1),
    ] {
        let resp = get_with_host(server.port, &host, "/", &[]);
        assert_eq!(resp.status, 421, "Host {host}");
        assert_eq!(resp.header("content-security-policy"), Some(CSP));
    }
    let ok = get_with_host(
        server.port,
        &format!("localhost:{}", server.port),
        "/assets/app.css",
        &[],
    );
    assert_eq!(ok.status, 200);
}

#[test]
fn cross_site_requests_get_403_and_generate_nothing() {
    let server = Server::start("cross-site");
    let own = format!("http://127.0.0.1:{}", server.port);
    let target = format!("/map.png?seed=44&{SIZE_4096}");
    for extra in [
        [("Sec-Fetch-Site", "cross-site")],
        [("Sec-Fetch-Site", "same-site")],
        [("Origin", "http://evil.example")],
        [("Origin", "null")],
    ] {
        let resp = server.get(&target, &extra);
        assert_eq!(resp.status, 403, "{extra:?}: {}", resp.text());
        assert_eq!(resp.header("content-security-policy"), Some(CSP));
    }
    assert!(
        !server.cache.join("44").exists(),
        "cross-site request generated a continent"
    );
    for extra in [
        [("Sec-Fetch-Site", "same-origin")],
        [("Sec-Fetch-Site", "none")],
        [("Origin", own.as_str())],
    ] {
        let resp = server.get("/assets/app.css", &extra);
        assert_eq!(resp.status, 200, "{extra:?}");
    }
}

#[test]
fn empty_query_falls_back_to_defaults() {
    let server = Server::start("defaults");
    let resp = server.get_json("/");
    assert_eq!(resp.status, 200, "{}", resp.text());
    let twin = resp.json();
    assert_eq!(twin["seed"], "1");
    assert_eq!(twin["k"], serde_json::json!([0, 0]));
    assert_eq!(twin["stage"], "relief");
    assert_eq!(twin["layer"], "height");
}

#[test]
fn bad_query_values_return_400_naming_the_field() {
    let server = Server::start("bad");
    let cases = [
        ("seed=abc", "seed"),
        ("seed=18446744073709551616", "seed"),
        ("k=1", "k"),
        ("k=1,x", "k"),
        ("stage=nope", "stage"),
        ("stage=relief&layer=nope", "layer"),
        ("zoom=3", "zoom"),
        (
            "p.relief.noise_amplitude_m=99999",
            "relief.noise_amplitude_m",
        ),
    ];
    for (query, field) in cases {
        let resp = server.get_json(&format!("/?{query}"));
        assert_eq!(resp.status, 400, "{query}: {}", resp.text());
        let body = resp.json();
        assert_eq!(body["field"], field, "{query}: {body}");
        assert!(body["error"].as_str().is_some_and(|e| !e.is_empty()));
    }
}

#[test]
fn error_responses_carry_security_headers_and_page_has_no_inline_script() {
    let server = Server::start("headers");
    let bad = server.get("/?seed=abc", &[]);
    let missing = server.get("/nope", &[]);
    let unknown_asset = server.get("/assets/evil.js", &[]);
    let misdirected = get_with_host(server.port, "evil.example", "/", &[]);
    for (resp, status) in [
        (&bad, 400),
        (&missing, 404),
        (&unknown_asset, 404),
        (&misdirected, 421),
    ] {
        assert_eq!(resp.status, status);
        assert_eq!(resp.header("content-security-policy"), Some(CSP));
        assert_eq!(resp.header("x-content-type-options"), Some("nosniff"));
    }
    let html = server.get(&format!("/?seed=42&{SIZE_4096}"), &[]).text();
    for tag in html.split("<script").skip(1) {
        let open = tag.split('>').next().unwrap_or("");
        assert!(
            open.contains("src=\"/assets/") || open.contains("type=\"application/json\""),
            "inline script tag: <script{open}>"
        );
    }
}

#[test]
fn catalogue_lists_stages_and_page_url_reproduces_the_view() {
    let server = Server::start("roundtrip");
    let twin = server
        .get_json(&format!(
            "/?seed=42&k=0,0&stage=uplift&layer=uplift&{SIZE_4096}"
        ))
        .json();
    let names: Vec<&str> = twin["catalogue"]["stages"]
        .as_array()
        .expect("catalogue stages")
        .iter()
        .filter_map(|s| s["name"].as_str())
        .collect();
    for stage in ["crust", "uplift", "relief"] {
        assert!(names.contains(&stage), "catalogue lacks {stage}: {names:?}");
    }
    let page_url = twin["page_url"].as_str().expect("page_url");
    let again = server.get_json(page_url).json();
    assert_eq!(again, twin);
}

#[test]
fn twin_carries_sorted_overrides_flat_and_canonical_urls() {
    let server = Server::start("canonical");
    let twin = server.get_json(&format!("/?{SIZE_4096}&seed=42")).json();
    assert_eq!(
        twin["overrides_flat"],
        serde_json::json!([
            ["world.size_max_blocks", "4096"],
            ["world.size_min_blocks", "4096"]
        ])
    );
    let query = "seed=42&k=0,0&stage=relief&layer=height\
                 &p.world.size_max_blocks=4096&p.world.size_min_blocks=4096";
    assert_eq!(twin["page_url"], format!("/?{query}"));
    assert_eq!(twin["map_url"], format!("/map.png?{query}"));
}

#[test]
fn concurrent_map_requests_return_identical_png_and_one_cache_file() {
    let server = Server::start("concurrent");
    let target = format!("/map.png?seed=43&{SIZE_4096}");
    let host = server.host();
    let (a, b) = std::thread::scope(|scope| {
        let first = scope.spawn(|| get_with_host(server.port, &host, &target, &[]));
        let second = scope.spawn(|| get_with_host(server.port, &host, &target, &[]));
        (first.join().unwrap(), second.join().unwrap())
    });
    assert_eq!(
        (a.status, b.status),
        (200, 200),
        "{} / {}",
        a.text(),
        b.text()
    );
    assert!(a.body == b.body, "concurrent PNG bodies differ");
    let dir = server.cache.join("43").join("k0_0");
    let names: Vec<String> = std::fs::read_dir(&dir)
        .expect("continent dir")
        .map(|e| {
            e.expect("dir entry")
                .file_name()
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    let relief = names
        .iter()
        .filter(|n| n.starts_with("relief-") && n.ends_with(".tmap"))
        .count();
    assert_eq!(relief, 1, "relief files in {names:?}");
    assert!(
        !names.iter().any(|n| n.contains(".tmp-")),
        "temp file left in {names:?}"
    );
}

// ---- VWR-04: cell inspector ----

/// The JSON twin of the default 4096-block view for seed 42.
fn twin_42(server: &Server) -> Value {
    server.get_json(&format!("/?seed=42&{SIZE_4096}")).json()
}

#[test]
fn cell_fragment_lists_every_stage_in_pipeline_order_with_units() {
    let server = Server::start("cell-fragment");
    let resp = server.get(
        &format!("/cell?seed=42&{SIZE_4096}&x=10&z=20"),
        &[("HX-Request", "true")],
    );
    assert_eq!(resp.status, 200, "{}", resp.text());
    assert!(
        resp.header("content-type")
            .is_some_and(|v| v.starts_with("text/html"))
    );
    let html = resp.text();
    assert!(!html.contains("<html"), "fragment is a full page: {html}");
    assert!(html.contains(r#"<table class="cell">"#), "{html}");
    let at = |needle: &str| {
        html.find(needle)
            .unwrap_or_else(|| panic!("fragment lacks {needle}: {html}"))
    };
    let (crust, uplift, relief) = (
        at("<td>crust</td>"),
        at("<td>uplift</td>"),
        at("<td>relief</td>"),
    );
    assert!(crust < uplift && uplift < relief, "stage order: {html}");
    assert!(html.contains("<td>m</td>"), "no metre units: {html}");
    assert!(html.contains("cell (10, 20)"), "caption: {html}");
}

#[test]
fn cell_json_lists_stages_and_layers_in_catalogue_order() {
    let server = Server::start("cell-json");
    let twin = twin_42(&server);
    let cell = server
        .get_json(&format!("/cell?seed=42&{SIZE_4096}&x=10&z=20"))
        .json();
    assert_eq!(cell["seed"], "42");
    assert_eq!(
        (cell["x"].as_u64(), cell["z"].as_u64()),
        (Some(10), Some(20))
    );
    let catalogue = twin["catalogue"]["stages"].as_array().expect("catalogue");
    let stages = cell["stages"].as_array().expect("cell stages");
    assert_eq!(stages.len(), catalogue.len());
    for (got, want) in stages.iter().zip(catalogue) {
        assert_eq!(got["stage"], want["name"]);
        assert_eq!(got["code_version"], want["code_version"]);
        assert!(got["cache_key"].as_str().is_some_and(|k| k.len() == 64));
        let names: Vec<&Value> = got["layers"]
            .as_array()
            .expect("layers")
            .iter()
            .map(|l| &l["name"])
            .collect();
        let expected: Vec<&Value> = want["layers"]
            .as_array()
            .expect("catalogue layers")
            .iter()
            .map(|l| &l["name"])
            .collect();
        assert_eq!(names, expected, "layer order of {}", got["stage"]);
        for (layer, spec) in got["layers"]
            .as_array()
            .unwrap()
            .iter()
            .zip(want["layers"].as_array().unwrap())
        {
            assert_eq!(layer["units"], spec["units"]);
            assert!(layer["value"].is_number(), "{layer}");
        }
    }
    // The relief stage's cache key is the one the twin reports for relief/height.
    assert_eq!(stages[stages.len() - 1]["cache_key"], twin["cache_key"]);
}

#[test]
fn cell_accepts_last_column_and_rejects_one_past_naming_the_axis() {
    let server = Server::start("cell-bounds");
    let twin = twin_42(&server);
    let (w, h) = (
        twin["width"].as_u64().unwrap(),
        twin["height"].as_u64().unwrap(),
    );
    let base = format!("/cell?seed=42&{SIZE_4096}");
    let last = server.get_json(&format!("{base}&x={}&z={}", w - 1, h - 1));
    assert_eq!(last.status, 200, "{}", last.text());
    for (query, field) in [(format!("x={w}&z=0"), "x"), (format!("x=0&z={h}"), "z")] {
        let resp = server.get_json(&format!("{base}&{query}"));
        assert_eq!(resp.status, 400, "{query}: {}", resp.text());
        assert_eq!(resp.json()["field"], field, "{query}");
    }
}

#[test]
fn cell_missing_or_malformed_coordinates_return_400_naming_the_field() {
    let server = Server::start("cell-bad");
    let cases = [
        ("x=1", "z"),
        ("z=1", "x"),
        ("x=abc&z=1", "x"),
        ("x=-1&z=1", "x"),
        ("x=1&z=1.5", "z"),
        ("x=1&z=", "z"),
        ("x=1&x=2&z=1", "x"),
    ];
    for (query, field) in cases {
        let resp = server.get_json(&format!("/cell?seed=42&{SIZE_4096}&{query}"));
        assert_eq!(resp.status, 400, "{query}: {}", resp.text());
        assert_eq!(resp.json()["field"], field, "{query}");
    }
}

#[test]
fn cell_without_htmx_or_json_is_a_standalone_page() {
    let server = Server::start("cell-page");
    let resp = server.get(&format!("/cell?seed=42&{SIZE_4096}&x=0&z=0"), &[]);
    assert_eq!(resp.status, 200, "{}", resp.text());
    let html = resp.text();
    assert!(html.starts_with("<!doctype html>"), "{html}");
    assert!(html.contains(r#"<link rel="stylesheet" href="/assets/app.css">"#));
    assert!(html.contains(r#"<table class="cell">"#));
}

#[test]
fn htmx_is_served_as_javascript_and_configured_without_eval() {
    let server = Server::start("htmx");
    let resp = server.get("/assets/htmx.min.js", &[]);
    assert_eq!(resp.status, 200);
    assert_eq!(
        resp.header("content-type"),
        Some("text/javascript; charset=utf-8")
    );
    assert!(resp.text().contains(r#"version:"2.0.11""#));
    let html = server.get(&format!("/?seed=42&{SIZE_4096}"), &[]).text();
    assert!(
        html.contains(
            r#"<meta name="htmx-config" content='{"allowEval":false,"allowScriptTags":false,"includeIndicatorStyles":false}'>"#
        ),
        "{html}"
    );
    let htmx = html.find("/assets/htmx.min.js").expect("htmx script tag");
    let app = html.find("/assets/app.js").expect("app script tag");
    assert!(htmx < app, "htmx must load before app.js");
    assert!(html.contains(r#"<div id="inspector"></div>"#));
}

// ---- VWR-03 / VWR-02: render options, legend and overrides in the URL ----

#[test]
fn log_scale_on_signed_height_is_refused_naming_log() {
    let server = Server::start("log-refused");
    let resp = server.get_json(&format!(
        "/map.png?seed=42&{SIZE_4096}&stage=relief&layer=height&log=1"
    ));
    assert_eq!(resp.status, 400, "{}", resp.text());
    let body = resp.json();
    assert_eq!(body["field"], "log", "{body}");
    let error = body["error"].as_str().unwrap_or("");
    assert!(error.contains("log scale"), "{body}");
}

#[test]
fn range_colour_map_and_hillshade_reach_the_sidecar() {
    let server = Server::start("render-opts");
    let base = format!("/map.png?seed=42&{SIZE_4096}&stage=relief&layer=height");
    let ranged = server.get_json(&format!("{base}&min=-100&max=100"));
    assert_eq!(ranged.status, 200, "{}", ranged.text());
    assert_eq!(ranged.json()["range"], serde_json::json!([-100.0, 100.0]));
    let viridis = server.get_json(&format!("{base}&cmap=viridis")).json();
    assert_eq!(viridis["colour_map"], "viridis");
    let flat = server.get_json(&format!("{base}&hs=0")).json();
    assert_eq!(flat["hillshade"], false);
    let shaded = server.get_json(&base).json();
    assert_eq!(shaded["hillshade"], true);
    let png_on = server.get(&base, &[]);
    let png_off = server.get(&format!("{base}&hs=0"), &[]);
    assert_eq!((png_on.status, png_off.status), (200, 200));
    assert!(png_on.body != png_off.body, "hs=0 rendered the same PNG");
}

#[test]
fn bad_render_options_return_400_naming_the_field() {
    let server = Server::start("render-bad");
    let base = format!("/map.png?seed=42&{SIZE_4096}&stage=relief&layer=height");
    let cases = [
        ("min=-100", "max"),
        ("max=100", "min"),
        ("min=abc&max=1", "min"),
        ("min=0&max=inf", "max"),
        ("min=5&max=1", "min"),
        ("cmap=rainbow", "cmap"),
        ("log=yes", "log"),
        ("hs=2", "hs"),
    ];
    for (query, field) in cases {
        let resp = server.get_json(&format!("{base}&{query}"));
        assert_eq!(resp.status, 400, "{query}: {}", resp.text());
        assert_eq!(resp.json()["field"], field, "{query}");
    }
}

#[test]
fn legend_png_is_as_tall_as_the_map_and_has_a_sidecar() {
    let server = Server::start("legend");
    let twin = twin_42(&server);
    let legend_url = twin["legend_url"].as_str().expect("legend_url");
    assert!(legend_url.starts_with("/legend.png?"), "{legend_url}");
    let resp = server.get(legend_url, &[]);
    assert_eq!(resp.status, 200, "{}", resp.text());
    assert_eq!(resp.header("content-type"), Some("image/png"));
    let (_, height) = png_size(&resp.body);
    assert_eq!(u64::from(height), twin["height"].as_u64().unwrap());
    let sidecar = server.get_json(legend_url).json();
    assert_eq!(sidecar["layer"], "height");
    assert_eq!(sidecar["units"], "m");
    assert_eq!(sidecar["cache_key"], twin["cache_key"]);
}

#[test]
fn view_keys_in_any_order_give_the_same_twin_with_canonical_urls() {
    let server = Server::start("order");
    let forward = server
        .get_json(&format!(
            "/?seed=42&k=0,0&stage=relief&layer=height&cmap=vik&hs=0&{SIZE_4096}"
        ))
        .json();
    let reverse = server
        .get_json(
            "/?p.world.size_min_blocks=4096&p.world.size_max_blocks=4096\
             &hs=0&cmap=vik&layer=height&stage=relief&k=0,0&seed=42",
        )
        .json();
    assert_eq!(forward, reverse);
    let query = "seed=42&k=0,0&stage=relief&layer=height&cmap=vik&hs=0\
                 &p.world.size_max_blocks=4096&p.world.size_min_blocks=4096";
    assert_eq!(forward["page_url"], format!("/?{query}"));
    assert_eq!(forward["map_url"], format!("/map.png?{query}"));
    assert_eq!(forward["legend_url"], format!("/legend.png?{query}"));
    assert_eq!(forward["render"]["colour_map"], "vik");
    assert_eq!(forward["render"]["hillshade"], false);
    assert_eq!(forward["render"]["log"], false);
    assert!(forward["render"]["range"].is_array());
    let ranged = server
        .get_json(&format!(
            "/?max=50&min=-50&log=0&hs=1&seed=42&stage=relief&{SIZE_4096}"
        ))
        .json();
    assert_eq!(
        ranged["page_url"],
        "/?seed=42&k=0,0&stage=relief&layer=height&min=-50&max=50\
         &p.world.size_max_blocks=4096&p.world.size_min_blocks=4096"
    );
}

#[test]
fn noise_override_changes_relief_key_but_not_crust_or_uplift() {
    let server = Server::start("override");
    let plain = format!("seed=42&{SIZE_4096}");
    let quiet = format!("{plain}&p.relief.noise_amplitude_m=0");
    let twin_plain = server.get_json(&format!("/?{plain}")).json();
    let twin_quiet = server.get_json(&format!("/?{quiet}")).json();
    assert_ne!(twin_plain["param_hash"], twin_quiet["param_hash"]);
    assert_ne!(twin_plain["cache_key"], twin_quiet["cache_key"]);
    assert_eq!(
        twin_quiet["overrides_flat"][0],
        serde_json::json!(["relief.noise_amplitude_m", "0"])
    );
    let keys = |query: &str| -> Vec<Value> {
        server.get_json(&format!("/cell?{query}&x=0&z=0")).json()["stages"]
            .as_array()
            .expect("stages")
            .iter()
            .map(|s| s["cache_key"].clone())
            .collect()
    };
    let (a, b) = (keys(&plain), keys(&quiet));
    assert_eq!(a[0], b[0], "crust key moved");
    assert_eq!(a[1], b[1], "uplift key moved");
    assert_ne!(a[2], b[2], "relief key did not move");
    assert_eq!(b[2], twin_quiet["cache_key"]);
}
