//! References to CSS variables that are nowhere to be found.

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

/// Takes out the tokens that refer to one that is neither in the import nor
/// `known`, and those that refer to them, and says why. A stylesheet often
/// counts on another file for a variable, or on one that can't be a token.
pub(crate) fn drop_missing(converted: &mut Converted, known: &BTreeSet<String>) {
    let mut lost: BTreeMap<(String, &str), String> = BTreeMap::new();
    // Until no token refers to one that is gone.
    loop {
        let light = tokens(&converted.doc);
        let dark = converted.dark.as_ref().map(tokens).unwrap_or_default();
        let mut changed = false;
        for (set, theme) in [(&light, ""), (&dark, " (dark)")] {
            for token in set.tokens.values() {
                let has = |path: &str| {
                    let in_dark = !theme.is_empty() && dark.get(path).is_some();
                    light.get(path).is_some() || in_dark || known.contains(path)
                };
                // A value with several parts can refer to a token in each.
                let Some(to) = aliases(&token.value).into_iter().find(|to| !has(to)) else {
                    continue;
                };
                changed = true;
                let doc = match theme {
                    "" => &mut converted.doc,
                    _ => converted.dark.as_mut().expect("it has this token"),
                };
                // Another file can make a group of a name that is a token here.
                let own = format!("{to}.{ROOT}");
                if token.value.is_string() && has(&own) {
                    let at = format!("/{}/$value", token.path.replace('.', "/"));
                    *doc.pointer_mut(&at).expect("it has this token") = format!("{{{own}}}").into();
                    continue;
                }
                let skipped = converted.gone.contains(to) || lost.contains_key(&(to.into(), ""));
                let why = match skipped {
                    true => "which was skipped",
                    false => "which is not in the file or the project",
                };
                lost.insert(
                    (token.path.clone(), theme),
                    format!("refers to `{to}`, {why}"),
                );
                take_out(doc, &token.path);
                // A dark value alone has no light one to change.
                if theme.is_empty()
                    && let Some(dark) = &mut converted.dark
                {
                    take_out(dark, &token.path);
                }
            }
            if changed {
                break;
            }
        }
        if !changed {
            break;
        }
    }
    if converted
        .dark
        .as_ref()
        .is_some_and(|d| tokens(d).tokens.is_empty())
    {
        converted.dark = None;
        converted.dark_from.clear();
    }
    let lost = lost.into_iter();
    converted
        .skipped
        .extend(lost.map(|((path, theme), why)| format!("{path}{theme}: {why}")));
}

fn tokens(doc: &Json) -> TokenSet {
    let mut set = TokenSet::default();
    // What was converted is valid, and what isn't is refused later.
    let _ = set.add_document(doc, Path::new(""));
    set
}
