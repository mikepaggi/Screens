//! Making design tokens, without a layer that has their value yet.

use super::token_modes::{dtcg, invalid};
use super::{EditError, add_described_token, token_value_for};
use crate::model::token_ref;
use crate::project::Project;
use crate::tokens::KINDS;
use serde_json::Value as Json;
use std::collections::BTreeMap;
use std::path::PathBuf;

/// A token as someone writes it: its type if they say it, its value, and what
/// it is for.
pub(super) struct New {
    pub kind: Option<String>,
    pub value: Json,
    pub description: Option<String>,
}

/// Reads a CSS color, a number of points, a `{token}`, or an object with the
/// `$value`, `$type` and `$description` that DTCG has.
pub(super) fn read(path: &str, given: &Json) -> Result<New, EditError> {
    let Json::Object(fields) = given else {
        return Ok(New {
            kind: None,
            value: given.clone(),
            description: None,
        });
    };
    let known = ["$value", "$type", "$description"];
    if let Some(other) = fields.keys().find(|k| !known.contains(&k.as_str())) {
        return Err(invalid(
            path,
            format!("unknown field `{other}`, expected `$value`, `$type` or `$description`"),
        ));
    }
    let text = |key: &str| match fields.get(key) {
        None => Ok(None),
        Some(Json::String(s)) => Ok(Some(s.clone())),
        Some(_) => Err(invalid(path, format!("`{key}` must be text"))),
    };
    let value = fields.get("$value").cloned();
    Ok(New {
        kind: text("$type")?,
        value: value.ok_or_else(|| invalid(path, "missing `$value`".into()))?,
        description: text("$description")?,
    })
}

/// The type and DTCG value of a token that isn't an alias.
fn typed(path: &str, new: &New) -> Result<(String, Json), EditError> {
    let at_path = |e| match e {
        EditError::Invalid { reason, .. } => invalid(path, reason),
        e => e,
    };
    if let Some(kind) = &new.kind {
        if new.value.is_null() {
            return Err(invalid(path, "has no value".into()));
        }
        if !KINDS.contains(&kind.as_str()) {
            let known = KINDS.join(", ");
            return Err(invalid(
                path,
                format!("no type `{kind}`; it is one of {known}"),
            ));
        }
        let value = dtcg(&new.value, Some(kind)).map_err(at_path)?;
        return Ok((kind.clone(), value));
    }
    if !matches!(new.value, Json::String(_) | Json::Number(_)) {
        return Err(invalid(
            path,
            "give a CSS color, a number of points or a `{token}`, or for another type an object with `$type` and `$value`".into(),
        ));
    }
    let (kind, value) = token_value_for("fill", &new.value).map_err(at_path)?;
    Ok((kind.into(), value))
}

/// Makes tokens from their values by path, each in the token file and group of
/// its nearest neighbors. One can be an alias of another that is made with it.
/// Returns the token files written.
pub fn create_tokens(
    project: &mut Project,
    tokens: &BTreeMap<String, Json>,
) -> Result<Vec<PathBuf>, EditError> {
    let mut left = Vec::new();
    for (path, given) in tokens {
        left.push((path, read(path, given)?));
    }
    let mut files = Vec::new();
    while !left.is_empty() {
        let before = left.len();
        let mut waiting = Vec::new();
        for (path, new) in left {
            let target = new.value.as_str().and_then(token_ref).map(str::to_owned);
            let (kind, value) = match target {
                // An alias has the type of its token, so that one goes first.
                Some(target) if project.tokens.get(&target).is_none() => {
                    if !tokens.contains_key(&target) {
                        return Err(invalid(path, format!("there is no token `{target}`")));
                    }
                    waiting.push((path, new));
                    continue;
                }
                Some(target) => {
                    let kind = project.tokens.kind_of(&target).ok().flatten();
                    let kind = kind.or_else(|| new.kind.clone()).ok_or_else(|| {
                        invalid(path, format!("`{target}` has no type; give a `$type`"))
                    })?;
                    if new.kind.as_ref().is_some_and(|k| *k != kind) {
                        return Err(invalid(path, format!("`{target}` is a {kind}")));
                    }
                    (kind, new.value.clone())
                }
                None => typed(path, &new)?,
            };
            let file =
                add_described_token(project, path, &kind, value, new.description.as_deref())?;
            if !files.contains(&file) {
                files.push(file);
            }
        }
        if waiting.len() == before {
            let (path, _) = waiting[0];
            return Err(invalid(path, "its aliases go round in a loop".into()));
        }
        left = waiting;
    }
    check_usable(project, tokens.keys())?;
    Ok(files)
}

/// Refuses tokens whose value can't be used. No other check finds a mistake in
/// one that nothing uses yet.
pub(super) fn check_usable<'a>(
    project: &Project,
    paths: impl Iterator<Item = &'a String>,
) -> Result<(), EditError> {
    for path in paths {
        let set = &project.tokens;
        let style = || match set.kind_of(path) {
            Ok(Some(kind)) if kind == "typography" => set.typography(path).err(),
            _ => set.motion(path).err(),
        };
        // `unusable` leaves out aliases: what they lead to is checked here.
        let why = set.resolve(path).err().map(|e| e.to_string());
        let why = why.or_else(|| set.unusable(path));
        if let Some(why) = why.or_else(|| style().map(|e| e.to_string())) {
            return Err(invalid(path, why));
        }
    }
    Ok(())
}
