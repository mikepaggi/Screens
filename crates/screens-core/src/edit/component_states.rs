//! Edits to a component of the project: its layers, and how they look in a
//! state, such as `hover` or `invalid+focus`.

use super::states::changed;
use super::{EditError, find, find_ref, set_node_field};
use crate::component_states::canonical;
use crate::model::{Component, ComponentState, NodeOverrides, Variants, field_keys, token_ref};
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
    let old = field_keys(field).try_fold(&node, |v, part| v.get(part))?;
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

/// The look of a component in the state `name`: for one `variant`, a prop and
/// its value, or whatever the variant.
#[derive(Clone, Copy, Debug)]
pub struct Look<'a> {
    pub component: &'a str,
    pub name: &'a str,
    pub variant: Option<(&'a str, &'a str)>,
}

/// Sets one field of a layer in a look, such as `outline.color`, and adds the
/// state if the component does not have it. Null takes the field away in that
/// look. `None` drops the change, so that the field is as it is without the
/// look; a state that then says nothing is removed.
pub fn set_look_field(
    project: &mut Project,
    look: Look,
    node_id: &str,
    field: &str,
    value: Option<Json>,
) -> Result<(), EditError> {
    if let Some(Json::String(s)) = &value
        && s.starts_with('{')
        && token_ref(s).is_none()
    {
        return Err(invalid(
            field,
            format!("`{s}` is not a {{token}} reference"),
        ));
    }
    with_component(project, look.component, |component| {
        if find_ref(std::slice::from_ref(&component.root), node_id).is_none() {
            return Err(no_layer(look.component, node_id));
        }
        let name = canonical(look.name);
        let state = component.states.entry(name.clone()).or_default();
        let looks = match look.variant {
            None => &mut state.overrides,
            Some((prop, value)) => {
                let by_value = state.variants.entry(prop.to_owned()).or_default();
                by_value.entry(value.to_owned()).or_default()
            }
        };
        let fields = looks.entry(node_id.to_owned()).or_default();
        let parts: Vec<&str> = field_keys(field).collect();
        match value {
            Some(value) => put(fields, &parts, value),
            None => drop_field(fields, &parts),
        }
        // Nothing is left behind that says nothing.
        looks.retain(|_, fields| !fields.is_empty());
        for by_value in state.variants.values_mut() {
            by_value.retain(|_, looks| !looks.is_empty());
        }
        state.variants.retain(|_, by_value| !by_value.is_empty());
        if *state == ComponentState::default() {
            component.states.remove(&name);
        }
        Ok(())
    })
}

fn put(fields: &mut Map<String, Json>, path: &[&str], value: Json) {
    let [key, rest @ ..] = path else { return };
    if rest.is_empty() {
        fields.insert((*key).to_owned(), value);
        return;
    }
    let inner = fields.entry(*key).or_insert(Json::Null);
    if !inner.is_object() {
        *inner = Json::Object(Map::new());
    }
    if let Json::Object(inner) = inner {
        put(inner, rest, value);
    }
}

fn drop_field(fields: &mut Map<String, Json>, path: &[&str]) {
    let [key, rest @ ..] = path else { return };
    if rest.is_empty() {
        fields.remove(*key);
    } else if let Some(Json::Object(inner)) = fields.get_mut(*key) {
        drop_field(inner, rest);
        if inner.is_empty() {
            fields.remove(*key);
        }
    }
}
