//! The addressable view (D-15): one stage layer of one continent with its render
//! options and parameter overrides, and the canonical query string that names it.
//! `tethys serve` builds every URL from this, and the native viewer shares it.

use crate::RenderOpts;

/// One view. Stage and layer are validated PIPELINE names.
#[derive(Debug, Clone, PartialEq)]
pub struct View {
    pub seed: u64,
    pub k: (i32, i32),
    pub stage: &'static str,
    pub layer: &'static str,
    /// Requested render options (`cmap`, `min`/`max`, `log`, `hs`); `None` and the
    /// defaults (log off, hillshade on) match `tethys render`.
    pub render: RenderOpts,
    /// `section.field` -> raw value, sorted by key (the canonical URL order).
    pub overrides_flat: Vec<(String, String)>,
}

/// seed, k, stage, layer, cmap, min, max, log, hs, then `p.*` pairs sorted by key.
/// Render keys appear only when they differ from the default (cmap and the range when
/// set, log only when on, hs only when off).
pub fn canonical_query(v: &View) -> String {
    let mut parts = vec![
        format!("seed={}", v.seed),
        format!("k={},{}", v.k.0, v.k.1),
        format!("stage={}", v.stage),
        format!("layer={}", v.layer),
    ];
    if let Some(cmap) = v.render.cmap {
        parts.push(format!("cmap={}", cmap.as_str()));
    }
    if let Some((lo, hi)) = v.render.range {
        parts.push(format!("min={lo}"));
        parts.push(format!("max={hi}"));
    }
    if v.render.log {
        parts.push("log=1".to_owned());
    }
    if !v.render.hillshade {
        parts.push("hs=0".to_owned());
    }
    for (key, value) in &v.overrides_flat {
        parts.push(format!("p.{}={}", pct(key), pct(value)));
    }
    parts.join("&")
}

/// Percent-encodes like JavaScript's `encodeURIComponent`, but keeps `,` literal so
/// `k=-1,0` stays readable.
pub fn pct(s: &str) -> String {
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

/// A continent grid cell written as `X,Z`, e.g. `0,0` or `-1,2`.
pub fn parse_k(s: &str) -> Result<(i32, i32), String> {
    let (x, z) = s
        .split_once(',')
        .ok_or_else(|| format!("expected X,Z, got {s:?}"))?;
    let parse = |v: &str| {
        v.trim()
            .parse::<i32>()
            .map_err(|e| format!("bad coordinate {v:?}: {e}"))
    };
    Ok((parse(x)?, parse(z)?))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Cmap;

    fn view(render: RenderOpts) -> View {
        View {
            seed: 42,
            k: (0, 0),
            stage: "relief",
            layer: "height",
            render,
            overrides_flat: vec![
                ("world.size_max_blocks".to_owned(), "4096".to_owned()),
                ("world.size_min_blocks".to_owned(), "4096".to_owned()),
            ],
        }
    }

    #[test]
    fn pct_matches_encode_uri_component_except_comma() {
        assert_eq!(pct("a b+c/é,-_.!~*'()"), "a%20b%2Bc%2F%C3%A9,-_.!~*'()");
    }

    #[test]
    fn parse_k_accepts_negative_cells() {
        assert_eq!(parse_k("-1,0"), Ok((-1, 0)));
        assert_eq!(parse_k("3,-7"), Ok((3, -7)));
    }

    #[test]
    fn parse_k_rejects_malformed_input() {
        assert!(parse_k("1").is_err());
        assert!(parse_k("a,1").is_err());
    }

    #[test]
    fn canonical_query_orders_keys_and_omits_default_render_keys() {
        let v = view(RenderOpts {
            cmap: Some(Cmap::Vik),
            range: None,
            log: false,
            hillshade: false,
        });
        assert_eq!(
            canonical_query(&v),
            "seed=42&k=0,0&stage=relief&layer=height&cmap=vik&hs=0\
             &p.world.size_max_blocks=4096&p.world.size_min_blocks=4096"
        );
    }

    #[test]
    fn canonical_query_writes_range_and_log_and_drops_hs_when_on() {
        let v = view(RenderOpts {
            cmap: Some(Cmap::Vik),
            range: Some((-50.0, 50.0)),
            log: true,
            hillshade: true,
        });
        assert_eq!(
            canonical_query(&v),
            "seed=42&k=0,0&stage=relief&layer=height&cmap=vik&min=-50&max=50&log=1\
             &p.world.size_max_blocks=4096&p.world.size_min_blocks=4096"
        );
    }
}
