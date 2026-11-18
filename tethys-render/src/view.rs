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
pub fn canonical_query(_v: &View) -> String {
    String::new()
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
