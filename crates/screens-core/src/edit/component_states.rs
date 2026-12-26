//! Edits to a component of the project: its layers, and how they look in a
//! state, such as `hover` or `invalid+focus`.

use super::states::changed;
use super::{EditError, find, find_ref, set_node_field};
use crate::model::{Component, ComponentState, NodeOverrides, Variants};
use crate::project::{Project, to_canonical_json};
use serde_json::{Map, Value as Json};

/// The fields of a state besides its look.
const STATE_FIELDS: [&str; 2] = ["when", "announce"];

fn invalid(field: &str, reason: String) -> EditError {
    EditError::Invalid {
        field: field.into(),
        reason,
    }
}

/// Changes a component of the project's own and writes its file.
fn with_component(
    project: &mut Project,
    id: &str,
    edit: impl FnOnce(&mut Component) -> Result<(), EditError>,
) -> Result<(), EditError> {
    let loaded = project.components.get(id);
    let loaded = loaded.ok_or_else(|| EditError::NoComponent(id.to_owned()))?;
    let (mut doc, path) = (loaded.doc.clone(), loaded.path.clone());
    if project.in_library(&path) {
        return Err(invalid(
            "component",
            format!("`{id}` is in the project's library, which is read-only"),
        ));
    }
    edit(&mut doc)?;
    // Where it was read from, as the file may be named otherwise.
    project.save_text(&path, &to_canonical_json(&doc))?;
    let loaded = project.components.get_mut(id);
    loaded.expect("it was read above").doc = doc;
    Ok(())
}

fn no_layer(component_id: &str, node_id: &str) -> EditError {
    invalid(
        "node",
        format!("component `{component_id}` has no layer `{node_id}`"),
    )
}

/// Sets one field of a component's layer, as [`super::set_field`] does on a
/// screen, everywhere the component is used.
pub fn set_component_field(
    project: &mut Project,
    component_id: &str,
    node_id: &str,
    field: &str,
    value: Json,
) -> Result<(), EditError> {
    with_component(project, component_id, |component| {
        let node = find(std::slice::from_mut(&mut component.root), node_id)
            .ok_or_else(|| no_layer(component_id, node_id))?;
        set_node_field(node, field, value)
    })
}

/// The prop or string that a component's layer shows in a field and `value`
/// would write plain text over, which would then be the same on every instance
/// or in every language.
pub fn replaced_reference(
    project: &Project,
    component_id: &str,
    node_id: &str,
    field: &str,
    value: &Json,
) -> Option<String> {
    let text = value.as_str()?;
    let root = &project.components.get(component_id)?.doc.root;
    let node = serde_json::to_value(find_ref(std::slice::from_ref(root), node_id)?).ok()?;
    let old = field.split('.').try_fold(&node, |v, part| v.get(part))?;
    let shows = |t: &str| t.contains("{props.") || t.contains("{strings.");
    let old = old.as_str().filter(|old| shows(old) && !shows(text))?;
    Some(old.to_owned())
}

/// Puts the layers in `change` in place of the same ones in `looks`. A layer
/// that is null, or changes nothing, goes back to how it normally looks. A
/// field that is null is kept, as that is how a look removes one.
fn replace_layers(looks: &mut NodeOverrides, change: &Json, field: &str) -> Result<(), EditError> {
    let layers = change.as_object().ok_or_else(|| {
        invalid(
            field,
            "it must be an object of the fields that change, by layer id".into(),
        )
    })?;
    for (layer, fields) in layers {
        match fields {
            Json::Null => {
                looks.remove(layer);
            }
            Json::Object(fields) if fields.is_empty() => {
                looks.remove(layer);
            }
            Json::Object(fields) => {
                looks.insert(layer.clone(), fields.clone());
            }
            _ => {
                return Err(invalid(
                    field,
                    format!("`{layer}` must be an object of the fields that change"),
                ));
            }
        }
    }
    Ok(())
}

fn replace_variants(all: &mut Variants, change: &Json) -> Result<(), EditError> {
    let object = |json: &Json| {
        json.as_object().cloned().ok_or_else(|| {
            invalid(
                "variants",
                "it must be keyed by prop, then by its value, then by layer id".into(),
            )
        })
    };
    for (prop, values) in object(change)? {
        let looks = all.entry(prop.clone()).or_default();
        for (value, layers) in object(&values)? {
            let look = looks.entry(value.clone()).or_default();
            replace_layers(look, &layers, &format!("variants.{prop}.{value}"))?;
            if look.is_empty() {
                looks.remove(&value);
            }
        }
        if looks.is_empty() {
            all.remove(&prop);
        }
    }
    Ok(())
}

/// Says how a component looks in a state, adding the state if it does not have
/// it. `change` has the state's fields. Those left out stay; in `overrides`
/// and `variants`, so do the layers left out, and a layer given replaces what
/// the state changed on it.
pub fn set_component_state(
    project: &mut Project,
    component_id: &str,
    name: &str,
    change: &Map<String, Json>,
) -> Result<(), EditError> {
    with_component(project, component_id, |component| {
        let state = component.states.entry(name.to_owned()).or_default();
        let mut said = change.clone();
        let looks = said.remove("overrides");
        let variants = said.remove("variants");
        *state = changed::<ComponentState>(state, &said, &STATE_FIELDS)?;
        if let Some(looks) = looks {
            replace_layers(&mut state.overrides, &looks, "overrides")?;
        }
        if let Some(variants) = variants {
            replace_variants(&mut state.variants, &variants)?;
        }
        Ok(())
    })
}

/// Removes a state's look from a component.
pub fn remove_component_state(
    project: &mut Project,
    component_id: &str,
    name: &str,
) -> Result<(), EditError> {
    with_component(project, component_id, |component| {
        let removed = component.states.remove(name);
        removed.map(|_| ()).ok_or_else(|| {
            invalid(
                "name",
                format!("component `{component_id}` has no state `{name}`"),
            )
        })
    })
}
