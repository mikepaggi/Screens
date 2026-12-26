//! References to CSS variables that are nowhere to be found, or that go in a
//! circle.

use super::{Converted, take_out};
use crate::modes::aliases;
use crate::tokens::{ROOT, TokenSet};
use serde_json::Value as Json;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

/// The paths of the tokens in an import, with those that only its dark theme has.
pub(crate) fn paths(converted: &Converted) -> BTreeSet<String> {
    let docs = std::iter::once(&converted.doc).chain(&converted.dark);
    docs.flat_map(|doc| tokens(doc).tokens.into_keys())
        .collect()
}

/// Takes out the tokens that refer to one that is neither in the imports nor
/// `known`, those that refer to themselves, directly or through others, and
/// those that refer to any of these, and says why. A stylesheet often counts on
/// another file for a variable, or on one that can't be a token.
pub(crate) fn drop_missing(imports: &mut [&mut Converted], known: &BTreeSet<String>) {
    // By import, path and theme.
    let mut lost: BTreeMap<(usize, String, &str), String> = BTreeMap::new();
    // Until no token refers to one that is gone.
    while drop_once(imports, known, &mut lost) {}
    for import in imports.iter_mut() {
        if import
            .dark
            .as_ref()
            .is_some_and(|d| tokens(d).tokens.is_empty())
        {
            import.dark = None;
            import.dark_from.clear();
        }
    }
    for ((i, path, theme), why) in lost {
        imports[i].skipped.push(format!("{path}{theme}: {why}"));
    }
}

/// Takes out the tokens that can't be resolved as things are: those of the light
/// theme, or else those of the dark one. Returns whether anything changed.
fn drop_once(
    imports: &mut [&mut Converted],
    known: &BTreeSet<String>,
    lost: &mut BTreeMap<(usize, String, &'static str), String>,
) -> bool {
    let light: Vec<TokenSet> = imports.iter().map(|c| tokens(&c.doc)).collect();
    let dark: Vec<TokenSet> = imports
        .iter()
        .map(|c| c.dark.as_ref().map(tokens).unwrap_or_default())
        .collect();
    let in_any = |sets: &[TokenSet], path: &str| sets.iter().any(|s| s.get(path).is_some());
    let light_refs = references(&light);
    // What the dark theme doesn't change is as in the light one.
    let mut dark_refs = light_refs.clone();
    dark_refs.extend(references(&dark));
    let mut changed = false;
    for (sets, refs, theme) in [(&light, &light_refs, ""), (&dark, &dark_refs, " (dark)")] {
        for (i, token) in sets
            .iter()
            .enumerate()
            .flat_map(|(i, set)| set.tokens.values().map(move |t| (i, t)))
        {
            let has = |path: &str| {
                in_any(&light, path)
                    || (!theme.is_empty() && in_any(&dark, path))
                    || known.contains(path)
            };
            // A value with several parts can refer to a token in each.
            let missing = aliases(&token.value).into_iter().find(|to| !has(to));
            let why = if let Some(to) = missing {
                // Another file can make a group of a name that is a token here.
                let own = format!("{to}.{ROOT}");
                if token.value.is_string() && has(&own) {
                    let at = format!("/{}/$value", token.path.replace('.', "/"));
                    let doc = themed(imports[i], theme);
                    *doc.pointer_mut(&at).expect("it has this token") = format!("{{{own}}}").into();
                    changed = true;
                    continue;
                }
                let skipped = imports.iter().any(|c| c.gone.contains(to))
                    || lost
                        .keys()
                        .any(|(_, path, theme)| path == to && theme.is_empty());
                let why = match skipped {
                    true => "which was skipped",
                    false => "which is not in the file or the project",
                };
                format!("refers to `{to}`, {why}")
            } else if token.value.is_string()
                && let Some(through) = leads_back(refs, &token.path)
            {
                match through == token.path {
                    true => "refers to itself".to_owned(),
                    false => format!("refers to itself through `{through}`"),
                }
            } else {
                continue;
            };
            changed = true;
            lost.insert((i, token.path.clone(), theme), why);
            take_out(themed(imports[i], theme), &token.path);
            // A dark value alone has no light one to change.
            if theme.is_empty()
                && let Some(dark) = &mut imports[i].dark
            {
                take_out(dark, &token.path);
            }
        }
        if changed {
            break;
        }
    }
    changed
}

fn themed<'a>(import: &'a mut Converted, theme: &str) -> &'a mut Json {
    match theme {
        "" => &mut import.doc,
        _ => import.dark.as_mut().expect("it has a token of this theme"),
    }
}

/// What each token is an alias of. More than one import can have the same token.
fn references(sets: &[TokenSet]) -> BTreeMap<&str, Vec<&str>> {
    let mut refs: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for token in sets.iter().flat_map(|s| s.tokens.values()) {
        let to = refs.entry(&token.path).or_default();
        // A composite's parts are values of their own.
        if token.value.is_string() {
            to.extend(aliases(&token.value));
        }
    }
    refs
}

/// The token that `path` refers to, when that leads back to `path`.
fn leads_back<'a>(refs: &BTreeMap<&str, Vec<&'a str>>, path: &str) -> Option<&'a str> {
    let of = |path: &str| refs.get(path).into_iter().flatten().copied();
    of(path).find(|first| {
        let mut seen = BTreeSet::new();
        let mut next = vec![*first];
        while let Some(at) = next.pop() {
            if at == path {
                return true;
            }
            if seen.insert(at) {
                next.extend(of(at));
            }
        }
        false
    })
}

fn tokens(doc: &Json) -> TokenSet {
    let mut set = TokenSet::default();
    // What was converted is valid, and what isn't is refused later.
    let _ = set.add_document(doc, Path::new(""));
    set
}
