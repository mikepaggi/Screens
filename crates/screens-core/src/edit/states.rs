//! Edits to what a screen says about its states and what its controls do. How
//! a state looks is edited with the same functions as a breakpoint, with
//! [`At::State`](super::At::State).

use super::{EditError, with_screen};
use crate::breakpoints::BreakpointError;
use crate::model::{Behavior, LayerBehavior, ScreenState};
use crate::project::Project;
use serde::de::DeserializeOwned;
use serde_json::{Map, Value as Json};

/// The fields of a state besides its look.
const STATE_FIELDS: [&str; 5] = ["when", "notNeeded", "screen", "announce", "focus"];
const LAYER_FIELDS: [&str; 5] = ["action", "goesTo", "shows", "rules", "notes"];

/// `old` with the fields in `change`, where null removes one.
pub(super) fn changed<T: serde::Serialize + DeserializeOwned>(
    old: &T,
    change: &Map<String, Json>,
    allowed: &[&str],
) -> Result<T, EditError> {
    let invalid = |field: &str, reason: String| EditError::Invalid {
        field: field.into(),
        reason,
    };
    let mut json = serde_json::to_value(old).expect("the model serializes");
    let fields = json.as_object_mut().expect("it is a struct");
    for (field, value) in change {
        if !allowed.contains(&field.as_str()) {
            let known = allowed.join("`, `");
            return Err(invalid(field, format!("it is not one of `{known}`")));
        }
        fields.remove(field);
        if !value.is_null() {
            fields.insert(field.clone(), value.clone());
        }
        // One at a time, to say which is wrong.
        serde_json::from_value::<T>(Json::Object(fields.clone()))
            .map_err(|e| invalid(field, e.to_string()))?;
    }
    Ok(serde_json::from_value(json).expect("just read"))
}

/// Says when a state happens, what is announced and so on, adding the state if
/// the screen does not have it. Fields left out stay, and null removes one.
pub fn set_state(
    project: &mut Project,
    screen_id: &str,
    name: &str,
    change: &Map<String, Json>,
) -> Result<(), EditError> {
    with_screen(project, screen_id, |screen| {
        let state = screen.states.entry(name.to_owned()).or_default();
        *state = changed::<ScreenState>(state, change, &STATE_FIELDS)?;
        Ok(())
    })
}

/// Gives a state another name, also where the screen's controls show it.
pub fn rename_state(
    project: &mut Project,
    screen_id: &str,
    name: &str,
    to: &str,
) -> Result<(), EditError> {
    with_screen(project, screen_id, |screen| {
        let invalid = |reason: String| EditError::Invalid {
            field: "to".into(),
            reason,
        };
        let to = to.trim();
        if to.is_empty() {
            return Err(invalid("a state needs a name".into()));
        }
        if to != name && screen.states.contains_key(to) {
            return Err(invalid(format!("the screen already has the state `{to}`")));
        }
        let state = screen
            .states
            .remove(name)
            .ok_or_else(|| BreakpointError::NoState {
                screen: screen_id.to_owned(),
                state: name.to_owned(),
            })?;
        screen.states.insert(to.to_owned(), state);
        for does in screen.behavior.layers.values_mut() {
            if does.shows.as_deref() == Some(name) {
                does.shows = Some(to.to_owned());
            }
        }
        Ok(())
    })
}

/// Removes a state and what it changes. Layers only it shows stay, hidden.
pub fn remove_state(project: &mut Project, screen_id: &str, name: &str) -> Result<(), EditError> {
    with_screen(project, screen_id, |screen| {
        screen.states.remove(name).map(|_| ()).ok_or_else(|| {
            BreakpointError::NoState {
                screen: screen_id.to_owned(),
                state: name.to_owned(),
            }
            .into()
        })
    })
}

/// Says what a layer does, which can be inside an instance. Fields left out
/// stay, and null removes one.
pub fn set_layer_behavior(
    project: &mut Project,
    screen_id: &str,
    node_id: &str,
    change: &Map<String, Json>,
) -> Result<(), EditError> {
    with_screen(project, screen_id, |screen| {
        let layers = &mut screen.behavior.layers;
        let old = layers.remove(node_id).unwrap_or_default();
        let new = changed::<LayerBehavior>(&old, change, &LAYER_FIELDS)?;
        if new != LayerBehavior::default() {
            layers.insert(node_id.to_owned(), new);
        }
        Ok(())
    })
}

/// Replaces the notes on how the whole screen behaves.
pub fn set_behavior_notes(
    project: &mut Project,
    screen_id: &str,
    notes: Vec<String>,
) -> Result<(), EditError> {
    with_screen(project, screen_id, |screen| {
        let layers = std::mem::take(&mut screen.behavior.layers);
        screen.behavior = Behavior { notes, layers };
        Ok(())
    })
}
