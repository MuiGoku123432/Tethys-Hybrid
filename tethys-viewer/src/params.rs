//! The parameter override form (D-09): one section for `world` and one per PIPELINE
//! stage, each listing the fields of its resolved defaults. Nothing here names a
//! field, so the form follows whatever parameters the engine declares.

use std::collections::BTreeMap;

use serde_json::Value;
use tethys_engine::params::{Overrides, ParamError};

/// Sections with their default field values, the edited fields (`section.field` ->
/// raw text) and errors placed under a field or at the top.
pub struct ParamForm {
    sections: Vec<(String, Vec<(String, Value)>)>,
    edits: BTreeMap<String, String>,
    errors: BTreeMap<String, String>,
    top_error: Option<String>,
}

impl ParamForm {
    /// `world` from `resolve_section::<WorldParams>(None, "world")`, then each PIPELINE
    /// stage from its `resolve_params(None)`. Fields come out in key order.
    pub fn from_defaults() -> Result<ParamForm, String> {
        Ok(ParamForm {
            sections: Vec::new(),
            edits: BTreeMap::new(),
            errors: BTreeMap::new(),
            top_error: None,
        })
    }

    /// Sets the raw text of field `key`; the default's text removes the edit.
    pub fn edit(&mut self, _key: &str, _text: &str) {}

    pub fn reset(&mut self, _key: &str) {}

    /// The edits through `Overrides::set`, with the sorted `overrides_flat`.
    pub fn overrides(&self) -> Result<(Overrides, Vec<(String, String)>), ParamError> {
        Ok((Overrides::default(), Vec::new()))
    }

    /// Under the field when `e.field` is a `section.field` of the form, else at the top.
    pub fn place_error(&mut self, e: ParamError) {
        self.top_error = Some(e.message);
    }

    pub fn clear_errors(&mut self) {}
}

#[cfg(test)]
mod tests {
    use super::*;
    use tethys_engine::params::WorldParams;
    use tethys_engine::stages::PIPELINE;

    fn form() -> ParamForm {
        ParamForm::from_defaults().unwrap()
    }

    fn keys_of(bytes: &[u8]) -> Vec<String> {
        let map: serde_json::Map<String, Value> = serde_json::from_slice(bytes).unwrap();
        map.keys().cloned().collect()
    }

    fn crust_first(f: &ParamForm) -> String {
        let (_, fields) = f.sections.iter().find(|(s, _)| s == "crust").unwrap();
        format!("crust.{}", fields[0].0)
    }

    fn error(field: &str) -> ParamError {
        ParamError {
            field: field.to_owned(),
            message: format!("bad {field}"),
        }
    }

    #[test]
    fn sections_are_world_then_pipeline_with_their_default_keys() {
        let f = form();
        let names: Vec<_> = f.sections.iter().map(|(s, _)| s.as_str()).collect();
        let expected: Vec<_> = std::iter::once("world")
            .chain(PIPELINE.iter().map(|s| s.name()))
            .collect();
        assert_eq!(names, expected);

        let world = serde_json::to_vec(&WorldParams::default()).unwrap();
        let mut sources = vec![keys_of(&world)];
        sources.extend(PIPELINE.iter().map(|s| keys_of(&s.resolve_params(None).unwrap())));
        for ((name, fields), keys) in f.sections.iter().zip(sources) {
            let got: Vec<_> = fields.iter().map(|(k, _)| k.clone()).collect();
            assert_eq!(got, keys, "{name}");
        }
        assert!(f.sections[0].1.iter().any(|(k, _)| k == "size_min_blocks"));
    }

    #[test]
    fn edits_become_sorted_overrides_built_with_set() {
        let mut f = form();
        let crust = crust_first(&f);
        f.edit("world.jitter_frac", "0.5");
        f.edit(&crust, "0.5");
        let (overrides, flat) = f.overrides().unwrap();

        let mut expected = vec![
            ("world.jitter_frac".to_owned(), "0.5".to_owned()),
            (crust, "0.5".to_owned()),
        ];
        expected.sort();
        assert_eq!(flat, expected);
        let mut built = Overrides::default();
        for (path, raw) in &expected {
            built.set(path, raw).unwrap();
        }
        assert_eq!(overrides, built);
    }

    #[test]
    fn default_text_or_reset_removes_the_edit() {
        let mut f = form();
        f.edit("world.size_min_blocks", "8192");
        assert_eq!(f.overrides().unwrap().1.len(), 1);
        f.edit("world.size_min_blocks", "4096");
        assert!(f.overrides().unwrap().1.is_empty());

        f.edit("world.size_min_blocks", "8192");
        f.reset("world.size_min_blocks");
        assert!(f.overrides().unwrap().1.is_empty());
    }

    #[test]
    fn errors_go_under_a_form_field_or_to_the_top() {
        let mut f = form();
        f.place_error(error("world.size_min_blocks"));
        assert_eq!(
            f.errors.get("world.size_min_blocks").map(String::as_str),
            Some("bad world.size_min_blocks")
        );
        assert_eq!(f.top_error, None);

        for field in ["crust", "world.no_such_field", "params"] {
            f.place_error(error(field));
            assert_eq!(f.top_error, Some(format!("bad {field}")));
        }
        f.clear_errors();
        assert!(f.errors.is_empty() && f.top_error.is_none());
    }

    #[test]
    fn bool_default_is_a_checkbox_writing_true_or_false() {
        let mut f = form();
        let (_, fields) = &f.sections[0];
        let (_, default) = fields
            .iter()
            .find(|(k, _)| k == "experimental_small_sizes")
            .unwrap();
        assert_eq!(default, &Value::Bool(false));
        f.edit("world.experimental_small_sizes", "true");
        assert_eq!(
            f.overrides().unwrap().1,
            vec![("world.experimental_small_sizes".to_owned(), "true".to_owned())]
        );
        f.edit("world.experimental_small_sizes", "false");
        assert!(f.overrides().unwrap().1.is_empty());
    }
}
