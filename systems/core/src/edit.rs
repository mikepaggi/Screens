//! Shared DTCG document edits. Callers choose the writable file and guard the write.
use crate::tokens::{ROOT, TokenSet};
use serde_json::{Map, Value as Json};
use std::path::Path;

pub(crate) mod plan;
pub use plan::{Change, Plan, validate};

/// Check the dot-separated path before creating a new token.
pub fn validate_name(path: &str) -> Result<(), String> {
    let parts: Vec<_> = path.split('.').collect();
    // A group's own token, `color.text.$root`, is the one name with a `$`.
    let named = match parts.split_last() {
        Some((&ROOT, groups)) if !groups.is_empty() => groups,
        _ => &parts[..],
    };
    if named.iter().any(|p| {
        p.trim().is_empty() || p.starts_with('$') || p.contains(['{', '}']) || p.trim() != *p
    }) {
        return Err(format!(
            "`{path}` is not a token name; use dot-separated parts like `color.brand.primary`"
        ));
    }
    Ok(())
}

/// The group a token goes in, which is made if needed, and the type tokens in
/// it have unless they say otherwise.
pub fn token_group<'a>(
    doc: &'a mut Json,
    groups: &[&str],
    path: &str,
    file: &std::path::Path,
) -> Result<(&'a mut serde_json::Map<String, Json>, Option<String>), String> {
    let mut group = doc
        .as_object_mut()
        .ok_or_else(|| format!("{}: top level must be an object", file.display()))?;
    let kind = |group: &serde_json::Map<String, Json>| {
        let kind = group.get("$type").and_then(Json::as_str);
        kind.map(str::to_owned)
    };
    let mut inherited = kind(group);
    for part in groups {
        let entry = group
            .entry(part.to_string())
            .or_insert_with(|| Json::Object(Default::default()));
        group = entry
            .as_object_mut()
            .filter(|o| !o.contains_key("$value"))
            .ok_or_else(|| format!("`{part}` in `{path}` is a token, not a group"))?;
        inherited = kind(group).or(inherited);
    }
    Ok((group, inherited))
}

/// Write a value without losing metadata or repeating the inherited type.
pub fn put<'a>(
    doc: &'a mut Json,
    path: &str,
    file: &Path,
    kind: Option<&str>,
    value: Json,
) -> Result<&'a mut Map<String, Json>, String> {
    let parts: Vec<&str> = path.split('.').collect();
    let (last, groups) = parts.split_last().expect("split never yields nothing");
    let (group, inherited) = token_group(doc, groups, path, file)?;
    let entry = group
        .entry(last.to_string())
        .or_insert_with(|| Json::Object(Map::new()));
    let token = entry
        .as_object_mut()
        .ok_or_else(|| format!("`{path}` is not a token"))?;
    if let Some(kind) = kind
        && !token.contains_key("$type")
        && inherited.as_deref() != Some(kind)
    {
        token.insert("$type".into(), Json::from(kind));
    }
    token.insert("$value".into(), value);
    Ok(token)
}

/// Why a resolved value cannot be used, even if no design refers to it.
pub fn problem(set: &TokenSet, path: &str) -> Option<String> {
    let style = || match set.kind_of(path) {
        Ok(Some(kind)) if kind == "typography" => set.typography(path).err(),
        _ => set.motion(path).err(),
    };
    // `unusable` leaves out aliases: what they lead to is checked here.
    let why = set.resolve(path).err().map(|e| e.to_string());
    let why = why.or_else(|| set.unusable(path));
    why.or_else(|| style().map(|e| e.to_string()))
}
