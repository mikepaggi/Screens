//! Changing the values of tokens, in every mode or in one, such as dark.

use super::{EditError, token_group, token_value_for};
use crate::model::token_ref;
use crate::modes::tidy;
use crate::project::Project;
use serde_json::{Map, Value as Json};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

pub(super) fn invalid(field: &str, reason: String) -> EditError {
    EditError::Invalid {
        field: field.into(),
        reason,
    }
}

pub(super) fn read(file: &Path) -> Result<Json, EditError> {
    let bad = |e: String| invalid("token", format!("{}: {e}", file.display()));
    let text = std::fs::read_to_string(file).map_err(|e| bad(e.to_string()))?;
    serde_json::from_str(&text).map_err(|e| bad(e.to_string()))
}

/// The files that a `$ref` in the resolver names, wherever it is in `json`.
fn files_in(json: &Json, dir: &Path, out: &mut Vec<PathBuf>) {
    match json {
        Json::Object(all) => {
            if let Some(file) = all.get("$ref").and_then(Json::as_str)
                && !file.contains('#')
            {
                out.push(tidy(&dir.join(file)));
            }
            all.values().for_each(|v| files_in(v, dir, out));
        }
        Json::Array(all) => all.iter().for_each(|v| files_in(v, dir, out)),
        _ => {}
    }
}

/// The file that a token's value in a mode is in or goes into: of the mode's
/// own files, the one that has it, else the one sharing the longest group with
/// it. Never one that is used for something else too, as that would change with
/// it, and never one outside the project or in its library. Absolute.
pub fn token_mode_file(
    project: &Project,
    path: &str,
    collection: &str,
    mode: &str,
) -> Result<PathBuf, EditError> {
    // Unlike what a screen can be set to, one picked by width will do.
    let known = project.modes.collection(collection);
    if !known.is_some_and(|c| c.modes.iter().any(|m| m == mode)) {
        let (_, reason) = project
            .modes
            .problem(collection, mode)
            .filter(|(code, _)| *code != "bad-value")
            .unwrap_or_else(|| ("", format!("`{collection}` has no mode `{mode}`")));
        return Err(invalid("mode", reason));
    }
    let resolver = project.modes.file.as_ref();
    let resolver = resolver.expect("a collection comes from a resolver");
    let resolver = tidy(&project.root.join(resolver));
    let doc = read(&resolver)?;
    let dir = resolver.parent().unwrap_or(Path::new(""));
    let mut every = Vec::new();
    files_in(&doc, dir, &mut every);
    let mut own = Vec::new();
    files_in(
        &doc["modifiers"][collection]["contexts"][mode],
        dir,
        &mut own,
    );
    own.retain(|f| project.is_own(f) && every.iter().filter(|e| *e == f).count() == 1);

    if let Some(token) = project.modes.value_in(path, collection, mode) {
        let file = tidy(&token.file);
        if own.contains(&file) {
            return Ok(file);
        }
        return Err(invalid(
            "token",
            format!(
                "the value of `{path}` in `{mode}` is in {}, which can't be edited here: it is read-only, used for something else too, or the resolver file itself",
                file.strip_prefix(tidy(&project.root))
                    .unwrap_or(&file)
                    .display()
            ),
        ));
    }
    let shared = |file: &PathBuf| {
        let Ok(doc) = read(file) else { return 0 };
        let mut at = Some(&doc);
        let groups = path.split('.').take_while(|part| {
            at = at.and_then(|v| v.get(part));
            at.is_some()
        });
        groups.count()
    };
    // Of those that are equal, the last wins, as it does when they are read.
    own.into_iter().max_by_key(shared).ok_or_else(|| {
        let is_default = known.is_some_and(|c| c.default == mode);
        invalid(
            "mode",
            if is_default {
                format!("`{mode}` is the default of `{collection}` and has no token file of its own: it shows the token's ordinary value")
            } else {
                format!("`{mode}` has no token file of the project's own; add one to its `contexts` in the resolver file first")
            },
        )
    })
}

/// A value as someone writes it, as DTCG has it for a type.
pub(super) fn dtcg(value: &Json, kind: Option<&str>) -> Result<Json, EditError> {
    let field = match (kind, value) {
        (_, Json::String(s)) if token_ref(s).is_some() => return Ok(value.clone()),
        (Some("color"), Json::String(_)) => "fill",
        (Some("dimension"), Json::Number(_)) => "width",
        (Some("color" | "dimension"), v) if !v.is_object() => {
            let wanted = match kind {
                Some("color") => "a CSS color",
                _ => "a number of points",
            };
            return Err(invalid(
                "value",
                format!("`{v}` must be {wanted} or a `{{token}}`"),
            ));
        }
        _ => return Ok(value.clone()),
    };
    match token_value_for(field, value) {
        Ok((_, value)) => Ok(value),
        Err(EditError::Invalid { reason, .. }) => Err(invalid("value", reason)),
        Err(e) => Err(e),
    }
}

/// Takes a token out, and the groups that are left with nothing in them.
pub(super) fn remove(group: &mut Map<String, Json>, parts: &[&str]) {
    let Some((first, rest)) = parts.split_first() else {
        return;
    };
    if rest.is_empty() {
        group.shift_remove(*first);
    } else if let Some(Json::Object(inner)) = group.get_mut(*first) {
        remove(inner, rest);
        if inner.keys().all(|k| k == "$type") {
            group.shift_remove(*first);
        }
    }
}

/// The project's own files that give a token a value, in any mode. Absolute.
pub(super) fn own_token_files(project: &Project, path: &str) -> Result<Vec<PathBuf>, EditError> {
    let theirs = match project.every_token().find(|t| t.path == path) {
        None => return Err(invalid("token", format!("there is no token `{path}`"))),
        Some(token) => !project.is_own(&token.file),
    };
    let root = tidy(&project.root);
    let mut files = Vec::new();
    for source in &project.modes.sources {
        let file = tidy(&root.join(source));
        if project.is_own(&file) && has(&read(&file)?, path) && !files.contains(&file) {
            files.push(file);
        }
    }
    if files.is_empty() {
        let reason = match theirs {
            true => format!("`{path}` is the library's, which is read-only"),
            false => format!(
                "`{path}` is not in a token file of its own, such as when it is written inside the resolver file; change it there by hand"
            ),
        };
        return Err(invalid("token", reason));
    }
    Ok(files)
}

/// Whether a token file has the token itself.
fn has(doc: &Json, path: &str) -> bool {
    let token = path.split('.').try_fold(doc, |at, part| at.get(part));
    token.is_some_and(|t| t.get("$value").is_some())
}

/// Puts a value in a token file, with its type unless a group gives that.
/// Everything else the token has there stays.
fn put<'a>(
    doc: &'a mut Json,
    path: &str,
    file: &Path,
    kind: Option<&str>,
    value: Json,
) -> Result<&'a mut Map<String, Json>, EditError> {
    let parts: Vec<&str> = path.split('.').collect();
    let (last, groups) = parts.split_last().expect("split never yields nothing");
    let (group, inherited) = token_group(doc, groups, path, file)?;
    let entry = group
        .entry(last.to_string())
        .or_insert_with(|| Json::Object(Map::new()));
    let token = entry
        .as_object_mut()
        .ok_or_else(|| invalid("token", format!("`{path}` is not a token")))?;
    if let Some(kind) = kind
        && !token.contains_key("$type")
        && inherited.as_deref() != Some(kind)
    {
        token.insert("$type".into(), Json::from(kind));
    }
    token.insert("$value".into(), value);
    Ok(token)
}

/// The file that gives a token its ordinary value. Absolute.
pub fn token_value_file(project: &Project, path: &str) -> Result<PathBuf, EditError> {
    let Some(token) = project.tokens.get(path) else {
        let reason = format!("there is no token `{path}`; create it first");
        return Err(invalid("token", reason));
    };
    let file = tidy(&token.file);
    if own_token_files(project, path)?.contains(&file) {
        return Ok(file);
    }
    let reason = format!(
        "the value of `{path}` is in {}, which can't be edited here",
        file.display()
    );
    Err(invalid("token", reason))
}

/// Changes the ordinary value of tokens, which every mode without a value of
/// its own shows. Values are as for [`super::create_tokens`]. A token keeps its
/// type, and its description unless there is a new one. Returns the files
/// written.
pub fn set_tokens(
    project: &mut Project,
    tokens: &BTreeMap<String, Json>,
) -> Result<Vec<PathBuf>, EditError> {
    let mut docs: BTreeMap<PathBuf, Json> = BTreeMap::new();
    for (path, given) in tokens {
        let file = token_value_file(project, path)?;
        let new = super::new_tokens::read(path, given)?;
        let kind = project.tokens.kind_of(path).ok().flatten();
        if new.kind.is_some() && new.kind != kind {
            let now = kind.unwrap_or_else(|| "token without a type".into());
            return Err(invalid(
                path,
                format!("is a {now}, and its type can't change"),
            ));
        }
        if new.value.is_null() {
            return Err(invalid(
                path,
                "has no value; to remove a token, delete it".into(),
            ));
        }
        if let Some(target) = new.value.as_str().and_then(token_ref) {
            if project.tokens.get(target).is_none() {
                return Err(invalid(path, format!("there is no token `{target}`")));
            }
            let theirs = project.tokens.kind_of(target).ok().flatten();
            if theirs != kind {
                let theirs = theirs.unwrap_or_else(|| "token without a type".into());
                return Err(invalid(path, format!("`{target}` is a {theirs}")));
            }
        }
        let value = dtcg(&new.value, kind.as_deref()).map_err(|e| match e {
            EditError::Invalid { reason, .. } => invalid(path, reason),
            e => e,
        })?;
        if !docs.contains_key(&file) {
            docs.insert(file.clone(), read(&file)?);
        }
        let doc = docs.get_mut(&file).expect("it was just read");
        let token = put(doc, path, &file, kind.as_deref(), value)?;
        if let Some(text) = new.description {
            token.insert("$description".into(), Json::from(text));
        }
    }
    for (file, doc) in &docs {
        project.save_token_file(file, doc)?;
    }
    *project = Project::open(&project.root)?;
    super::new_tokens::check_usable(project, tokens.keys())?;
    Ok(docs.into_keys().collect())
}

/// The type of a token, which can exist only in the mode.
fn kind_in(
    project: &Project,
    path: &str,
    collection: &str,
    mode: &str,
) -> Result<Option<String>, EditError> {
    if project.tokens.get(path).is_some() {
        return Ok(project.tokens.kind_of(path).ok().flatten());
    }
    let here = [(collection.to_owned(), mode.to_owned())];
    let tokens = project.tokens_in(&here.into_iter().collect());
    if tokens.get(path).is_none() {
        return Err(invalid(
            "token",
            format!("there is no token `{path}`; create it first"),
        ));
    }
    Ok(tokens.kind_of(path).ok().flatten())
}

/// Gives tokens values of their own in one mode of a collection, or with null
/// takes them away, so that the mode shows the ordinary value again. A color
/// can be CSS and a dimension a number. Colors that are used together, such as
/// a text and what is behind it, can only be changed together: one at a time,
/// the first would fail the contrast check. Returns the token files written.
pub fn set_token_modes(
    project: &mut Project,
    collection: &str,
    mode: &str,
    values: &BTreeMap<String, Json>,
) -> Result<Vec<PathBuf>, EditError> {
    // All worked out first, as writing one could change where another goes.
    let mut docs: BTreeMap<PathBuf, Json> = BTreeMap::new();
    let mut wanted = Vec::new();
    for (path, value) in values {
        let file = token_mode_file(project, path, collection, mode)?;
        let kind = kind_in(project, path, collection, mode)?;
        let value = if value.is_null() {
            if project.modes.value_in(path, collection, mode).is_none() {
                return Err(invalid(
                    "token",
                    format!("`{path}` has no value of its own in `{mode}`"),
                ));
            }
            None
        } else {
            let value = dtcg(value, kind.as_deref()).map_err(|e| match e {
                EditError::Invalid { reason, .. } => invalid(path, reason),
                e => e,
            })?;
            Some(value)
        };
        if !docs.contains_key(&file) {
            docs.insert(file.clone(), read(&file)?);
        }
        wanted.push((path, file, kind, value));
    }
    for (path, file, kind, value) in &wanted {
        let doc = docs.get_mut(file).expect("it was read above");
        let parts: Vec<&str> = path.split('.').collect();
        let Some(value) = value else {
            remove(doc.as_object_mut().expect("it was read as tokens"), &parts);
            continue;
        };
        put(doc, path, file, kind.as_deref(), value.clone())?;
    }
    for (file, doc) in &docs {
        project.save_token_file(file, doc)?;
    }
    *project = Project::open(&project.root)?;
    for (path, _, _, value) in &wanted {
        let now = project.modes.value_in(path, collection, mode);
        if now.map(|t| &t.value) != value.as_ref() {
            return Err(invalid(
                "token",
                format!("another file of `{mode}` sets `{path}` too, and wins; change it there"),
            ));
        }
    }
    Ok(docs.into_keys().collect())
}
