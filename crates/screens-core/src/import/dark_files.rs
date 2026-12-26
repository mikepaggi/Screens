//! A dark theme in JSON files of its own.

use super::{
    Converted, ImportError, Source, convert_together, finish, merged, take_out, token_set,
};
use crate::tokens::TokenSet;
use serde_json::{Map, Value as Json};
use std::collections::BTreeSet;
use std::path::Path;

/// The tokens of several files, with those of the `dark` ones as the values
/// they have in a dark theme. What is the same in both themes is only in the
/// light one, and listed.
pub(super) fn convert_themes(light: &[Source], dark: &[Source]) -> Result<Converted, ImportError> {
    if let Some(css) = light.iter().chain(dark).find(|s| super::is_css(&s.name)) {
        return Err(ImportError::Invalid(format!(
            "{}: only JSON files can be given as dark; CSS says in its selectors what is",
            css.name
        )));
    }
    let mut all = convert_together(light)?;
    let found = compare(&[&all], dark)?;
    all.skipped.extend(found.skipped);
    all.dark = found.doc;
    all.dark_from = dark.iter().map(label).collect();
    all.same = found.same.into_iter().map(|path| (path, None)).collect();
    Ok(all)
}

/// What dark files change in the tokens of others.
#[derive(Default)]
pub(crate) struct DarkValues {
    pub doc: Option<Json>,
    /// The files, as people know them.
    pub from: Vec<String>,
    pub skipped: Vec<String>,
    /// The tokens that keep the value of the light files: they give the same one,
    /// or none.
    same: BTreeSet<String>,
}

pub(super) const NO_CHANGE: &str = "the dark files: change none of the tokens";

/// The values that `dark` files give the tokens of the `light` ones, without
/// those that are the same.
pub(crate) fn dark_values(
    light: &[&Converted],
    dark: &[Source],
) -> Result<DarkValues, ImportError> {
    let mut found = compare(light, dark)?;
    if found.doc.is_none() {
        found.skipped.push(NO_CHANGE.into());
    }
    Ok(found)
}

fn compare(light: &[&Converted], dark: &[Source]) -> Result<DarkValues, ImportError> {
    let (mut doc, mut gone, twice) = merged(dark)?;
    let mut base = TokenSet::default();
    for light in light {
        base.add_document(&light.doc, Path::new("the light files"))
            .map_err(|e| ImportError::Invalid(e.to_string()))?;
    }
    let mut left_out = |doc: &mut Json, path: &str, why: String| {
        take_out(doc, path);
        gone.push((path.to_owned(), why));
    };
    for token in token_set(&doc, "the dark files")?.tokens.values() {
        let path = &token.path;
        let inside = |path: &str, group: &str| {
            let rest = path.strip_prefix(group);
            rest.is_some_and(|rest| rest.starts_with('.'))
        };
        let there = base.get(path);
        if there.is_none() && light.iter().any(|l| l.gone.contains(path)) {
            left_out(&mut doc, path, "its light value was skipped".into());
        } else if there.is_none()
            && base
                .tokens
                .keys()
                .any(|b| inside(b, path) || inside(path, b))
        {
            let why = "is a token in one theme and a group in the other";
            left_out(&mut doc, path, why.into());
        } else if let Some((l, d)) =
            there.and_then(|t| Some((t.kind.as_ref()?, token.kind.as_ref()?)))
            && l != d
        {
            let why = format!("is a {d}, and a {l} in the light theme");
            left_out(&mut doc, path, why);
        }
    }
    let found = finish(doc, gone, "the dark files", " (dark)")?;
    // One that was skipped has another value, which isn't known.
    let known = base.tokens.keys().filter(|p| !found.gone.contains(*p));
    let mut same: BTreeSet<String> = known.cloned().collect();
    let mut all = DarkValues {
        skipped: found.skipped,
        ..DarkValues::default()
    };
    all.skipped.extend(twice);
    let mut doc = found.doc;
    for token in token_set(&doc, "the dark files")?.tokens.values() {
        if base
            .get(&token.path)
            .is_some_and(|t| t.value == token.value)
        {
            take_out(&mut doc, &token.path);
        } else {
            same.remove(&token.path);
        }
    }
    all.same = same;
    prune(&mut doc);
    if doc != Json::Object(Map::new()) {
        all.doc = Some(doc);
        all.from = dark.iter().map(label).collect();
    }
    Ok(all)
}

/// Takes out the groups that have no tokens.
fn prune(group: &mut Json) {
    let Json::Object(group) = group else { return };
    if group.contains_key("$value") {
        return;
    }
    group.retain(|key, child| {
        if key.starts_with('$') && key != crate::tokens::ROOT {
            return true;
        }
        prune(child);
        child
            .as_object()
            .is_some_and(|o| o.contains_key("$value") || o.keys().any(|k| is_name(k)))
    });
    if !group.keys().any(|k| is_name(k)) {
        group.clear();
    }
}

fn is_name(key: &str) -> bool {
    !key.starts_with('$') || key == crate::tokens::ROOT
}

/// A file's name with its folder, as `finn-dark/colors.json`: the folder is
/// often what says which theme it is.
fn label(source: &Source) -> String {
    let path = source.path.as_deref();
    let folder = path.and_then(Path::parent).and_then(Path::file_name);
    match folder.and_then(|f| f.to_str()) {
        Some(folder) => format!("{folder}/{}", source.name),
        None => source.name.clone(),
    }
}

/// What to do about files whose names say that they are a dark theme, when values
/// of one of them were left out. `clashed` has the places of those that had any.
pub(super) fn advice(sources: &[Source], clashed: &[usize]) -> Option<String> {
    let is_dark = |s: &Source| {
        label(s)
            .split(|c: char| !c.is_ascii_alphanumeric())
            .any(|word| word.eq_ignore_ascii_case("dark"))
    };
    let lost = clashed.iter().any(|i| is_dark(&sources[*i]));
    let dark = sources.iter().filter(|s| is_dark(s));
    let dark: Vec<String> = dark.map(label).collect();
    lost.then(|| {
        format!(
            "{}: looks like a dark theme; to make it a mode, give it as `dark`",
            dark.join(", ")
        )
    })
}
