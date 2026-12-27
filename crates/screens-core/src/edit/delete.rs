//! Deleting screens, components and tokens that nothing uses any more.

use super::EditError;
use super::sections::take_out_of_sections;
use super::token_modes::{invalid, own_token_files, read, remove};
use crate::design_system::token_usages;
use crate::model::Severity;
use crate::project::{Loaded, MANIFEST_FILE, Project};
use crate::usages::PlaceKind;
use serde::Deserialize;
use serde_json::Value as Json;
use std::collections::BTreeSet;
use std::path::PathBuf;

/// What [`delete`] can delete.
#[derive(Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Deletable {
    Screen,
    Component,
    Token,
}

/// How many uses a refusal names.
const MAX_NAMED: usize = 10;

/// The files that deleting these can write or remove. Absolute.
pub fn files_to_delete(
    project: &Project,
    kind: Deletable,
    ids: &BTreeSet<String>,
) -> Result<Vec<PathBuf>, EditError> {
    let mut files = BTreeSet::new();
    for id in ids {
        match kind {
            Deletable::Screen => {
                let screen = project.screen(id);
                let screen = screen.ok_or_else(|| EditError::NoScreen(id.clone()))?;
                files.insert(project.root.join(&screen.path));
                let sections = project.sections.values();
                let listed = sections.filter(|s| s.doc.screens.contains(id));
                files.extend(listed.map(|s| project.root.join(&s.path)));
                if project.manifest.screens.contains(id) {
                    files.insert(project.root.join(MANIFEST_FILE));
                }
            }
            Deletable::Component => {
                let component = project.components.get(id);
                let component = component.ok_or_else(|| EditError::NoComponent(id.clone()))?;
                if project.in_library(&component.path) {
                    let reason = format!("`{id}` is the library's, which is read-only");
                    return Err(invalid("component", reason));
                }
                files.insert(project.root.join(&component.path));
            }
            Deletable::Token => files.extend(own_token_files(project, id)?),
        }
    }
    Ok(files.into_iter().collect())
}

/// Deletes these together, so they can use each other. Refused while anything
/// else uses one of them. A screen also leaves its section and the screen order.
pub fn delete(
    project: &mut Project,
    kind: Deletable,
    ids: &BTreeSet<String>,
) -> Result<(), EditError> {
    let files = files_to_delete(project, kind, ids)?;
    // What it uses is not known, so it could be one of these.
    let unread = project.load_diagnostics.iter().find(|d| {
        d.severity == Severity::Error
            && ["parse", "duplicate-id", "token-file", "resolver"].contains(&d.code.as_ref())
    });
    if let Some(unread) = unread {
        let reason = format!("a file can't be read, and it could use this; fix it first: {unread}");
        return Err(invalid("ids", reason));
    }
    let uses = match kind {
        Deletable::Screen => screen_uses(project, ids),
        Deletable::Component => component_uses(project, ids),
        Deletable::Token => token_uses(project, ids),
    };
    if !uses.is_empty() {
        let mut named = uses[..uses.len().min(MAX_NAMED)].join("; ");
        if uses.len() > MAX_NAMED {
            named += &format!("; and {} more", uses.len() - MAX_NAMED);
        }
        let reason = format!("still in use: {named}. Change or delete those first");
        return Err(invalid("ids", reason));
    }
    match kind {
        Deletable::Screen => {
            for id in ids {
                take_out_of_sections(project, id)?;
                project.remove_file(&project.screens[id].path)?;
                project.screens.remove(id);
            }
            let listed = project.manifest.screens.len();
            project.manifest.screens.retain(|id| !ids.contains(id));
            if project.manifest.screens.len() != listed {
                project.save_manifest()?;
            }
        }
        Deletable::Component => {
            for id in ids {
                project.remove_file(&project.components[id].path)?;
                project.components.remove(id);
            }
        }
        Deletable::Token => {
            for file in &files {
                let mut doc = read(file)?;
                let all = doc.as_object_mut().expect("it was read as tokens");
                for id in ids {
                    remove(all, &id.split('.').collect::<Vec<_>>());
                }
                project.save_token_file(file, &doc)?;
            }
            *project = Project::open(&project.root)?;
            for id in ids {
                let left = project.every_token().find(|t| t.path == *id);
                if let Some(left) = left.filter(|t| project.is_own(&t.file)) {
                    let file = left.file.display();
                    let reason = format!("`{id}` is also in {file}, where it can't be edited here");
                    return Err(invalid("token", reason));
                }
            }
        }
    }
    Ok(())
}

/// What shows, opens or explores the screens, each as `` `use` in `file` ``.
fn screen_uses(project: &Project, ids: &BTreeSet<String>) -> Vec<String> {
    let mut uses = Vec::new();
    let screens = project.screens.values();
    let others = screens.filter(|s| !ids.contains(&s.doc.id));
    for Loaded { path, doc } in others.chain(project.templates.values()) {
        if let Some(id) = doc.explores.as_ref().filter(|id| ids.contains(*id)) {
            uses.push(format!("{path} explores `{id}`"));
        }
        for (name, state) in &doc.states {
            if let Some(id) = state.screen.as_ref().filter(|id| ids.contains(*id)) {
                uses.push(format!("the state `{name}` in {path} shows `{id}`"));
            }
        }
        for (layer, does) in &doc.behavior.layers {
            if let Some(id) = does.goes_to.as_ref().filter(|id| ids.contains(*id)) {
                uses.push(format!("`{layer}` in {path} goes to `{id}`"));
            }
        }
    }
    uses
}

/// The layers that are an instance of one of the components, in any layout,
/// also one that is never shown, and the slots that allow one.
fn component_uses(project: &Project, ids: &BTreeSet<String>) -> Vec<String> {
    let mut uses = Vec::new();
    let mut add = |path: &str, doc: Json| {
        let mut found = BTreeSet::new();
        instances(&doc, None, ids, &mut found);
        uses.extend(found.into_iter().map(|(layer, id)| match layer {
            Some(layer) => format!("`{layer}` in {path} is a `{id}`"),
            None => format!("{path} has a `{id}`"),
        }));
    };
    let json = |doc: Result<Json, _>| doc.expect("documents always serialize");
    for s in project.screens.values().chain(project.templates.values()) {
        add(&s.path, json(serde_json::to_value(&s.doc)));
    }
    let components = project.components.values();
    let components: Vec<_> = components.filter(|c| !ids.contains(&c.doc.id)).collect();
    for c in &components {
        add(&c.path, json(serde_json::to_value(&c.doc)));
    }
    for c in components {
        for (name, slot) in &c.doc.slots {
            for id in slot.allow.iter().filter(|id| ids.contains(*id)) {
                uses.push(format!("the slot `{name}` in {} allows `{id}`", c.path));
            }
        }
    }
    uses
}

/// Finds `component` fields. Overrides are by layer id, and layers have their
/// own `id`, so the nearest of either names the layer.
fn instances(
    json: &Json,
    layer: Option<&str>,
    ids: &BTreeSet<String>,
    found: &mut BTreeSet<(Option<String>, String)>,
) {
    match json {
        Json::Array(all) => all.iter().for_each(|v| instances(v, layer, ids, found)),
        Json::Object(fields) => {
            let layer = fields.get("id").and_then(Json::as_str).or(layer);
            if let Some(id) = fields.get("component").and_then(Json::as_str)
                && ids.contains(id)
            {
                found.insert((layer.map(str::to_owned), id.to_owned()));
            }
            for (key, value) in fields {
                // The words of an instance are not layers.
                if key != "props" {
                    let inside = if value.is_object() {
                        Some(key.as_str())
                    } else {
                        layer
                    };
                    instances(value, inside, ids, found);
                }
            }
        }
        _ => {}
    }
}

/// The layers, tokens and breakpoints that use one of the tokens.
fn token_uses(project: &Project, ids: &BTreeSet<String>) -> Vec<String> {
    let mut uses = Vec::new();
    for id in ids {
        // The library's value shows again.
        if let Some(library) = &project.library
            && library.overrides.contains(id)
        {
            continue;
        }
        let used = token_usages(project, id);
        for place in used.uses {
            let kind = match place.kind {
                PlaceKind::Screen => "screen",
                PlaceKind::Component => "component",
                PlaceKind::Template => "template",
            };
            for layer in place.layers {
                let of = layer.id.map(|l| format!(" of `{l}`")).unwrap_or_default();
                let field = layer.field;
                uses.push(format!(
                    "`{field}`{of} in the {kind} `{}` is `{id}`",
                    place.id
                ));
            }
        }
        let tokens = used.tokens.into_iter().filter(|t| !ids.contains(t));
        uses.extend(tokens.map(|t| format!("the token `{t}` refers to `{id}`")));
        if let Some(name) = used.breakpoint {
            let screens = project.screens.values().chain(project.templates.values());
            let at = screens.filter(|s| s.doc.breakpoints.contains_key(&name));
            uses.extend(at.map(|s| format!("{} has the breakpoint `{name}`", s.path)));
        }
    }
    uses
}
