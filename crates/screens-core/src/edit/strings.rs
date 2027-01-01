//! Writing string files: setting strings and their translations, and turning
//! the text of a layer or a component's prop into a string.

use super::{At, EditError, check_editable, find, layers_at, set_field_at, set_path, stored_value};
use crate::model::{Component, Node, PropType, field_keys};
use crate::project::{Project, to_canonical_json};
use crate::strings::{StringFile, canonical, has_string_ref, is_id, string_ref};
use serde_json::{Map, Value as Json, json};
use std::collections::BTreeMap;
use std::path::PathBuf;

fn invalid(field: &str, reason: impl Into<String>) -> EditError {
    EditError::Invalid {
        field: field.into(),
        reason: reason.into(),
    }
}

/// Every string file [`set_strings`], [`extract_string`] and
/// [`extract_component_string`] may write in a language, so a caller can put
/// them back.
pub fn string_files(project: &Project, locale: Option<&str>) -> Result<Vec<PathBuf>, EditError> {
    let strings = &project.strings;
    let locale = match locale {
        Some(l) => strings.writable(l).map_err(|e| invalid("locale", e))?,
        None => strings.source_locale.clone(),
    };
    let mut files: Vec<PathBuf> = strings
        .files
        .values()
        .map(|f| project.root.join(&f.path))
        .collect();
    let own = project.root.join(strings.path_for(&locale));
    if !files.contains(&own) {
        files.push(own);
    }
    Ok(files)
}

/// Sets strings by id in one language, or the source language for `None`,
/// and what each is for (`descriptions`, source only). A language's file is
/// created when it has none.
///
/// A translation notes the source text it was made from, so it can be told
/// when that changes. `None` as the text removes the string: from the source,
/// that removes its translations too.
pub fn set_strings(
    project: &mut Project,
    locale: Option<&str>,
    texts: &BTreeMap<String, Option<String>>,
    descriptions: &BTreeMap<String, String>,
) -> Result<(), EditError> {
    let strings = &project.strings;
    let source_locale = strings.source_locale.clone();
    let locale = match locale {
        Some(l) => strings.writable(l).map_err(|e| invalid("locale", e))?,
        None => source_locale.clone(),
    };
    let in_source = locale == source_locale;
    if !in_source && !descriptions.is_empty() {
        return Err(invalid(
            "descriptions",
            format!("they belong to the source language, `{source_locale}`"),
        ));
    }
    let source = strings.source().cloned().unwrap_or_default();
    let mut docs = BTreeMap::from([(locale.clone(), read(project, &locale)?)]);
    for (id, text) in texts {
        if !is_id(id) {
            return Err(invalid(
                "strings",
                format!("`{id}` is not a string id; use letters, digits, `_`, `-` and `.`"),
            ));
        }
        let Some(text) = text else {
            if !docs[&locale].contains_key(id) {
                let path = strings.path_for(&locale);
                return Err(invalid("strings", format!("{path} has no `{id}`")));
            }
            // Without its source text, a translation is of nothing.
            if in_source {
                for (other, file) in &strings.files {
                    if file.texts.contains_key(id) && !docs.contains_key(other) {
                        docs.insert(other.clone(), read(project, other)?);
                    }
                }
            }
            for doc in docs.values_mut() {
                doc.remove(id);
                doc.remove(&format!("@{id}"));
            }
            continue;
        };
        let doc = docs.get_mut(&locale).expect("it was read above");
        if !in_source {
            let Some(from) = source.texts.get(id) else {
                return Err(invalid(
                    "strings",
                    format!(
                        "there is no string `{id}` in the source language, `{source_locale}`; add it there first"
                    ),
                ));
            };
            attributes(doc, id)?.insert("source_text".into(), json!(from));
        }
        doc.insert(id.clone(), json!(text));
    }
    for (id, description) in descriptions {
        let doc = docs.get_mut(&locale).expect("it was read above");
        if !doc.contains_key(id) {
            return Err(invalid(
                "descriptions",
                format!("there is no string `{id}`"),
            ));
        }
        attributes(doc, id)?.insert("description".into(), json!(description));
    }
    for (locale, doc) in docs {
        let path = project.strings.path_for(&locale);
        project.save_text(&path, &canonical(&doc))?;
        let file = StringFile::from_doc(path, &doc);
        project.strings.files.insert(locale, file);
    }
    Ok(())
}

/// Makes `change` to a string in every language, and to the source text each
/// translation says it was made from, so none becomes out of date by it.
pub(super) fn rewrite_string(
    project: &mut Project,
    id: &str,
    change: &dyn Fn(&str) -> String,
) -> Result<(), EditError> {
    let files = project.strings.files.iter();
    let having: Vec<String> = files
        .filter(|(_, f)| f.texts.contains_key(id))
        .map(|(locale, _)| locale.clone())
        .collect();
    for locale in having {
        let mut doc = read(project, &locale)?;
        let from = format!("/@{id}/source_text");
        let mut whole = Json::Object(std::mem::take(&mut doc));
        for place in [format!("/{id}"), from] {
            if let Some(Json::String(text)) = whole.pointer_mut(&place) {
                *text = change(text);
            }
        }
        let Json::Object(doc) = whole else { continue };
        let path = project.strings.path_for(&locale);
        project.save_text(&path, &canonical(&doc))?;
        let file = StringFile::from_doc(path, &doc);
        project.strings.files.insert(locale, file);
    }
    Ok(())
}

/// A language's file as it is, or a new one.
fn read(project: &Project, locale: &str) -> Result<Map<String, Json>, EditError> {
    let path = project.strings.path_for(locale);
    match std::fs::read_to_string(project.root.join(&path)) {
        Ok(text) => {
            serde_json::from_str(&text).map_err(|e| invalid("strings", format!("{path}: {e}")))
        }
        Err(_) => Ok(Map::from_iter([("@@locale".to_owned(), json!(locale))])),
    }
}

/// A string's `@` attributes, to add to.
fn attributes<'a>(
    doc: &'a mut Map<String, Json>,
    id: &str,
) -> Result<&'a mut Map<String, Json>, EditError> {
    doc.entry(format!("@{id}"))
        .or_insert_with(|| json!({}))
        .as_object_mut()
        .ok_or_else(|| invalid("strings", format!("`@{id}` must be an object")))
}

/// Turns the plain text in a layer's field into a string of the source
/// language, and points the field at it. The field is `text`, `a11y.label`,
/// `a11y.hint` or a text prop such as `props.label`. An id that has the same
/// text already is used again. At a breakpoint, text the breakpoint overrides
/// is what is turned; otherwise the base design's is, for every breakpoint.
pub fn extract_string<'a>(
    project: &mut Project,
    screen_id: &str,
    node_id: &str,
    field: &str,
    id: &str,
    at: impl Into<At<'a>>,
) -> Result<(), EditError> {
    check_editable(node_id)?;
    let at = at.into();
    let (own, value) = stored_value(project, screen_id, node_id, field, at)?;
    let at = if own { at } else { At::Base };
    let mut nodes = project.screens[screen_id].doc.children.clone();
    let node = find(&mut nodes, node_id).ok_or_else(|| EditError::NoNode(node_id.to_owned()))?;
    check_text_field(project, node, field)?;
    let value = to_string(project, field, node_id, &value, id)?;
    set_field_at(project, screen_id, node_id, field, value, at)
}

/// Where a component has text of its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ComponentText<'a> {
    /// A field of one of its layers, as [`extract_string`] takes it.
    Layer { node: &'a str, field: &'a str },
    /// The default of one of its text props.
    Prop(&'a str),
}

/// [`extract_string`] for the text of a component, so that every screen using
/// it shows the string.
pub fn extract_component_string(
    project: &mut Project,
    component_id: &str,
    at: ComponentText,
    id: &str,
) -> Result<(), EditError> {
    let loaded = project.components.get(component_id);
    let mut doc: Component = loaded
        .ok_or_else(|| EditError::NoComponent(component_id.to_owned()))?
        .doc
        .clone();
    if project.in_library(&project.components[component_id].path) {
        return Err(invalid(
            "component",
            format!("`{component_id}` is in the project's library, which is read-only"),
        ));
    }
    match at {
        ComponentText::Prop(name) => {
            let prop = doc.props.get_mut(name);
            let prop = prop
                .filter(|p| p.kind == PropType::String)
                .ok_or_else(|| invalid("prop", format!("`{name}` is not a text prop")))?;
            let value = prop.default.clone().unwrap_or(Json::Null);
            prop.default = Some(to_string(project, "default", name, &value, id)?);
        }
        ComponentText::Layer {
            node: node_id,
            field,
        } => {
            check_editable(node_id)?;
            let node = find(std::slice::from_mut(&mut doc.root), node_id).ok_or_else(|| {
                let reason = format!("component `{component_id}` has no layer `{node_id}`");
                invalid("node", reason)
            })?;
            check_text_field(project, node, field)?;
            let mut json = serde_json::to_value(&*node).expect("nodes serialize");
            let value = field_keys(field).try_fold(&json, |v, part| v.get(part));
            let value = value.cloned().unwrap_or(Json::Null);
            // Props are filled in before strings are, so a string can't have one.
            if let Some(text) = value.as_str().filter(|t| t.contains("{props.")) {
                return Err(invalid(
                    field,
                    format!("`{text}` shows a prop; turn the prop's default into a string instead"),
                ));
            }
            let value = to_string(project, field, node_id, &value, id)?;
            let fields = json.as_object_mut().expect("a node is an object");
            set_path(fields, field, value)?;
            *node = serde_json::from_value(json).map_err(|e| invalid(field, e.to_string()))?;
        }
    }
    // Where it was read from, as the file may be named otherwise.
    let path = project.components[component_id].path.clone();
    project.save_text(&path, &to_canonical_json(&doc))?;
    let loaded = project.components.get_mut(component_id);
    loaded.expect("it was read above").doc = doc;
    Ok(())
}

/// Refuses a field that can't refer to a string.
fn check_text_field(project: &Project, node: &Node, field: &str) -> Result<(), EditError> {
    if let Some(prop) = field.strip_prefix("props.") {
        let component = node.component.as_ref();
        let component = component.and_then(|c| project.components.get(c));
        let kind = component
            .and_then(|c| c.doc.props.get(prop))
            .map(|p| p.kind);
        if kind != Some(PropType::String) {
            return Err(invalid(field, format!("`{prop}` is not a text prop")));
        }
    } else if !["text", "a11y.label", "a11y.hint"].contains(&field) {
        return Err(invalid(
            field,
            "only `text`, `a11y.label`, `a11y.hint` and text props such as `props.label` can be strings",
        ));
    }
    Ok(())
}

/// Makes the plain text `value`, which `owner` has in `field`, the source text
/// of the string `id`, and gives the reference to put in its place.
fn to_string(
    project: &mut Project,
    field: &str,
    owner: &str,
    value: &Json,
    id: &str,
) -> Result<Json, EditError> {
    let text = match value {
        Json::String(s) if has_string_ref(s) => {
            return Err(invalid(field, format!("it already shows a string, `{s}`")));
        }
        Json::String(s) if !s.trim().is_empty() => s.clone(),
        _ => {
            return Err(invalid(
                field,
                format!("`{owner}` has no text of its own there"),
            ));
        }
    };
    let source = project.strings.source();
    match source.and_then(|s| s.texts.get(id)) {
        Some(has) if *has == text => {}
        Some(has) => {
            return Err(invalid(
                "id",
                format!("the string `{id}` exists and says \"{has}\"; choose another id"),
            ));
        }
        None => {
            let texts = BTreeMap::from([(id.to_owned(), Some(text))]);
            set_strings(project, None, &texts, &BTreeMap::new())?;
        }
    }
    Ok(Json::from(string_ref(id)))
}

/// The reference to a string that setting a field to `value` would replace
/// with plain text, which would leave its translations behind.
pub fn replaced_string<'a>(
    project: &Project,
    screen_id: &str,
    node_id: &str,
    field: &str,
    value: &Json,
    at: impl Into<At<'a>>,
) -> Option<String> {
    fn lost(old: &Json, new: &Json) -> Option<String> {
        match (old, new) {
            (Json::String(old), Json::String(new)) => {
                (has_string_ref(old) && !has_string_ref(new)).then(|| old.clone())
            }
            (Json::Object(old), Json::Object(new)) => {
                old.iter().find_map(|(key, old)| lost(old, new.get(key)?))
            }
            _ => None,
        }
    }
    let mut nodes = layers_at(project, screen_id, at.into()).ok()?;
    let node = serde_json::to_value(find(&mut nodes, node_id)?).ok()?;
    let old = field_keys(field).try_fold(&node, |v, part| v.get(part))?;
    lost(old, value)
}
