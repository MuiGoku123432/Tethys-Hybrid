//! The parameter override form (D-09): one section for `world` and one per PIPELINE
//! stage, each listing the fields of its resolved defaults; or, for a finite world,
//! one section per section its world key reads. Nothing here names a field, so the
//! form follows whatever parameters the engine declares.

use std::collections::BTreeMap;

use eframe::egui;
use serde_json::{Map, Value};
use tethys_engine::params::{Overrides, ParamError, WorldMapParams, WorldParams, resolve_section};
use tethys_engine::stages::tectonics::{PhysicalParams, TectonicsParams};
use tethys_engine::stages::{self, PIPELINE};

/// The stages whose sections a finite world's broad pass and regions read, after
/// `world_map` and `tectonics`.
const WORLD_STAGES: [&str; 3] = ["crust", "uplift", "relief"];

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
        let (_, world): (WorldParams, Vec<u8>) =
            resolve_section(None, "world").map_err(|e| e.to_string())?;
        let mut sections = vec![("world".to_owned(), fields_of(&world)?)];
        for stage in PIPELINE {
            let bytes = stage.resolve_params(None).map_err(|e| e.to_string())?;
            sections.push((stage.name().to_owned(), fields_of(&bytes)?));
        }
        Ok(ParamForm {
            sections,
            edits: BTreeMap::new(),
            errors: BTreeMap::new(),
            top_error: None,
        })
    }

    /// The sections a finite world reads: `world_map` (its width among them),
    /// `tectonics`, `physical` (the rules switch among them), then the broad
    /// pass's stages, each from its resolved defaults.
    pub fn for_world() -> Result<ParamForm, String> {
        let (_, map): (WorldMapParams, Vec<u8>) =
            resolve_section(None, "world_map").map_err(|e| e.to_string())?;
        let (_, tectonics): (TectonicsParams, Vec<u8>) =
            resolve_section(None, "tectonics").map_err(|e| e.to_string())?;
        let (_, physical): (PhysicalParams, Vec<u8>) =
            resolve_section(None, "physical").map_err(|e| e.to_string())?;
        let mut sections = vec![
            ("world_map".to_owned(), fields_of(&map)?),
            ("tectonics".to_owned(), fields_of(&tectonics)?),
            ("physical".to_owned(), fields_of(&physical)?),
        ];
        for name in WORLD_STAGES {
            let stage = stages::find(name).ok_or_else(|| format!("no stage {name}"))?;
            let bytes = stage.resolve_params(None).map_err(|e| e.to_string())?;
            sections.push((name.to_owned(), fields_of(&bytes)?));
        }
        Ok(ParamForm {
            sections,
            edits: BTreeMap::new(),
            errors: BTreeMap::new(),
            top_error: None,
        })
    }

    fn default_of(&self, key: &str) -> Option<&Value> {
        let (section, field) = key.split_once('.')?;
        let (_, fields) = self.sections.iter().find(|(s, _)| s == section)?;
        fields.iter().find(|(f, _)| f == field).map(|(_, v)| v)
    }

    /// True when `field` names a section of the form or one of its fields.
    pub fn owns(&self, field: &str) -> bool {
        let section = field.split_once('.').map_or(field, |(s, _)| s);
        self.sections.iter().any(|(s, _)| s == section)
    }

    /// Sets the raw text of field `key`; the default's text removes the edit.
    pub fn edit(&mut self, key: &str, text: &str) {
        let Some(default) = self.default_of(key) else {
            return;
        };
        if text == default_text(default) {
            self.edits.remove(key);
        } else {
            self.edits.insert(key.to_owned(), text.to_owned());
        }
    }

    pub fn reset(&mut self, key: &str) {
        self.edits.remove(key);
        self.errors.remove(key);
    }

    /// The edits through `Overrides::set`, with the sorted `overrides_flat`.
    pub fn overrides(&self) -> Result<(Overrides, Vec<(String, String)>), ParamError> {
        let mut overrides = Overrides::default();
        for (path, raw) in &self.edits {
            overrides.set(path, raw)?;
        }
        let flat = self
            .edits
            .iter()
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect();
        Ok((overrides, flat))
    }

    /// Under the field when `e.field` is a `section.field` of the form, else at the top.
    pub fn place_error(&mut self, e: ParamError) {
        if self.default_of(&e.field).is_some() {
            self.errors.insert(e.field, e.message);
        } else {
            self.top_error = Some(e.message);
        }
    }

    pub fn clear_errors(&mut self) {
        self.errors.clear();
        self.top_error = None;
    }

    /// One collapsible section per parameter section; editing only records the text
    /// (Regenerate applies it).
    pub fn ui(&mut self, ui: &mut egui::Ui) {
        if let Some(e) = &self.top_error {
            ui.colored_label(
                ui.visuals().error_fg_color,
                egui::RichText::new(e.as_str()).small(),
            );
        }
        // (key, new text) or (key, None) for a reset, applied after drawing.
        let mut actions: Vec<(String, Option<String>)> = Vec::new();
        for (section, fields) in &self.sections {
            egui::CollapsingHeader::new(section.as_str()).show(ui, |ui| {
                egui::Grid::new(("params", section.as_str()))
                    .num_columns(3)
                    .show(ui, |ui| {
                        for (field, default) in fields {
                            let key = format!("{section}.{field}");
                            if let Some(action) = self.field_row(ui, &key, field, default) {
                                actions.push((key, action));
                            }
                        }
                    });
            });
        }
        for (key, action) in actions {
            match action {
                Some(text) => self.edit(&key, &text),
                None => self.reset(&key),
            }
        }
    }

    /// One grid row: name (highlighted when edited), value widget, reset; the field's
    /// error goes on the next row. Returns the new text, or `Some(None)` for a reset.
    fn field_row(
        &self,
        ui: &mut egui::Ui,
        key: &str,
        field: &str,
        default: &Value,
    ) -> Option<Option<String>> {
        let edited = self.edits.get(key);
        let name = egui::RichText::new(field);
        ui.label(if edited.is_some() {
            name.strong().color(ui.visuals().warn_fg_color)
        } else {
            name
        });
        let mut action = None;
        if let Value::Bool(d) = default {
            let mut on = edited.map_or(*d, |t| t == "true");
            if ui.checkbox(&mut on, "").changed() {
                action = Some(Some(on.to_string()));
            }
        } else {
            let mut text = edited.cloned().unwrap_or_else(|| default_text(default));
            if ui
                .add(egui::TextEdit::singleline(&mut text).desired_width(90.0))
                .changed()
            {
                action = Some(Some(text));
            }
        }
        if edited.is_some()
            && ui
                .small_button("reset")
                .on_hover_text(format!("default {}", default_text(default)))
                .clicked()
        {
            action = Some(None);
        }
        ui.end_row();
        if let Some(m) = self.errors.get(key) {
            ui.label("");
            ui.colored_label(
                ui.visuals().error_fg_color,
                egui::RichText::new(m.as_str()).small(),
            );
            ui.end_row();
        }
        action
    }
}

fn fields_of(bytes: &[u8]) -> Result<Vec<(String, Value)>, String> {
    let map: Map<String, Value> = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
    Ok(map.into_iter().collect())
}

/// A string default shows bare (`Overrides::set` keeps unparsable text as a string);
/// anything else shows as its JSON text.
fn default_text(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        other => other.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
        sources.extend(
            PIPELINE
                .iter()
                .map(|s| keys_of(&s.resolve_params(None).unwrap())),
        );
        for ((name, fields), keys) in f.sections.iter().zip(sources) {
            let got: Vec<_> = fields.iter().map(|(k, _)| k.clone()).collect();
            assert_eq!(got, keys, "{name}");
        }
        assert!(f.sections[0].1.iter().any(|(k, _)| k == "size_min_blocks"));
    }

    #[test]
    fn for_world_lists_world_map_tectonics_physical_then_the_world_stages() {
        let mut f = ParamForm::for_world().unwrap();
        let names: Vec<_> = f.sections.iter().map(|(s, _)| s.as_str()).collect();
        let expected: Vec<_> = ["world_map", "tectonics", "physical"]
            .into_iter()
            .chain(WORLD_STAGES)
            .collect();
        assert_eq!(names, expected);
        let (_, fields) = f.sections.iter().find(|(s, _)| s == "physical").unwrap();
        let (_, rules) = fields.iter().find(|(k, _)| k == "rules").unwrap();
        assert_eq!(default_text(rules), "physical");
        f.edit("physical.rules", "kinematic");
        let (overrides, flat) = f.overrides().unwrap();
        assert_eq!(
            flat,
            [("physical.rules".to_owned(), "kinematic".to_owned())]
        );
        assert_eq!(
            overrides.section("physical").unwrap()["rules"],
            Value::String("kinematic".to_owned())
        );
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
        f.edit("world.size_min_blocks", "16384");
        assert_eq!(f.overrides().unwrap().1.len(), 1);
        f.edit("world.size_min_blocks", "8192");
        assert!(f.overrides().unwrap().1.is_empty());

        f.edit("world.size_min_blocks", "16384");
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
            vec![(
                "world.experimental_small_sizes".to_owned(),
                "true".to_owned()
            )]
        );
        f.edit("world.experimental_small_sizes", "false");
        assert!(f.overrides().unwrap().1.is_empty());
    }
}
