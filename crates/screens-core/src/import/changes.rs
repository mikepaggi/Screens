//! What importing over a file would do to the tokens in it.

use super::source::{edited, fingerprint};
use crate::design_system::{text, token_usages};
use crate::model::token_ref;
use crate::modes::{aliases, tidy};
use crate::project::{Project, rel};
use crate::tokens::{Token, TokenSet};
use crate::usages::PlaceKind;
use serde::Serialize;
use serde_json::Value as Json;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

/// The tokens an import adds, changes and removes in the files it replaces.
#[derive(Serialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Changes {
    pub added: Vec<TokenChange>,
    pub changed: Vec<TokenChange>,
    pub removed: Vec<TokenChange>,
    /// Files that were changed since they were imported, which this undoes.
    pub edited: Vec<String>,
    /// Files that don't say they were imported, with tokens this changes or
    /// removes. Someone may have written them.
    pub unknown: Vec<String>,
}

#[derive(Serialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct TokenChange {
    pub path: String,
    /// The mode the value is for, when it is not the default.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mode: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub from: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub to: Option<String>,
    /// What is different, when it isn't the value: `type`, `description`,
    /// `scopes`, `label` or `inferred`.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub also: Vec<&'static str>,
    /// What uses a removed token that no other file has, such as `screen home`.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub used_by: Vec<String>,
}

/// A file to replace: where it is, the mode it is for, and its new content.
pub(super) struct Replaced<'a> {
    pub file: &'a Path,
    pub mode: Option<&'a str>,
    pub doc: &'a Json,
}

impl Changes {
    /// Of files that exist. Those that can't be read have nothing to compare.
    pub(super) fn of(project: &Project, files: &[Replaced]) -> Changes {
        let mut changes = Changes::default();
        for Replaced { file, mode, doc } in files {
            let old = std::fs::read_to_string(file).ok();
            let Some(old) = old.and_then(|t| serde_json::from_str::<Json>(&t).ok()) else {
                continue;
            };
            let (before, after) = (tokens(&old, file), tokens(doc, file));
            let change = |path: &String| TokenChange {
                path: path.clone(),
                mode: mode.map(str::to_owned),
                from: before.get(path).map(|t| shown(&before, t)),
                to: after.get(path).map(|t| shown(&after, t)),
                ..TokenChange::default()
            };
            let mut lost = false;
            for (path, old) in &before.tokens {
                let Some(new) = after.get(path) else {
                    changes.removed.push(change(path));
                    lost = true;
                    continue;
                };
                let also: Vec<&str> = [
                    ("type", old.kind != new.kind),
                    ("description", old.description != new.description),
                    ("scopes", old.scopes != new.scopes),
                    ("label", old.label != new.label),
                    ("inferred", old.inferred != new.inferred),
                ]
                .into_iter()
                .filter_map(|(what, differs)| differs.then_some(what))
                .collect();
                if !same_value((&before, old), (&after, new)) || !also.is_empty() {
                    lost = true;
                    changes.changed.push(TokenChange {
                        also,
                        ..change(path)
                    });
                }
            }
            let new = after.tokens.keys().filter(|p| before.get(p).is_none());
            changes.added.extend(new.map(change));
            let name = rel(&project.root, file);
            match edited(&old) {
                Some(true) if fingerprint(&old) != fingerprint(doc) => changes.edited.push(name),
                None if lost => changes.unknown.push(name),
                _ => {}
            }
        }
        let files: Vec<PathBuf> = files.iter().map(|r| tidy(r.file)).collect();
        find_uses(project, &files, &mut changes.removed);
        changes
    }

    pub fn is_empty(&self) -> bool {
        self.added.is_empty() && self.changed.is_empty() && self.removed.is_empty()
    }

    /// Whether going ahead would lose something that isn't from an import.
    pub fn loses_edits(&self) -> bool {
        !self.edited.is_empty() || !self.unknown.is_empty()
    }

    /// Such as "2 tokens added, 1 changed, 0 removed".
    pub fn summary(&self) -> String {
        format!(
            "{} added, {} changed, {} removed",
            self.added.len(),
            self.changed.len(),
            self.removed.len()
        )
    }

    /// Why an import stops, and what it would have done.
    pub(super) fn refusal(&self) -> String {
        let why = |files: &[String], one: &str, many: &str| match files {
            [] => None,
            [file] => Some(format!("{file} {one}")),
            files => Some(format!("{} {many}", files.join(" and "))),
        };
        let edited = why(
            &self.edited,
            "was changed since it was imported",
            "were changed since they were imported",
        );
        let unknown = why(
            &self.unknown,
            "doesn't say it was imported, so its tokens may be someone's own",
            "don't say they were imported, so their tokens may be someone's own",
        );
        let why: Vec<String> = [edited, unknown].into_iter().flatten().collect();
        format!(
            "{}. Importing replaces the whole file: {}",
            why.join("; "),
            self.summary()
        )
    }
}

fn tokens(doc: &Json, file: &Path) -> TokenSet {
    let mut set = TokenSet::default();
    // A file with a mistake in it still has the tokens before that.
    let _ = set.add_document(doc, file);
    set
}

/// Whether two values are the same, such as `"#fff"` and the object DTCG has for
/// that color.
fn same_value((before, old): (&TokenSet, &Token), (after, new): (&TokenSet, &Token)) -> bool {
    let alias = |t: &Token| t.value.as_str().and_then(token_ref).is_some();
    if old.value == new.value || alias(old) || alias(new) {
        return old.value == new.value;
    }
    let (path, kind) = (&old.path, old.kind.as_deref());
    match kind.filter(|_| old.kind == new.kind) {
        // Rounded as they are shown: `#222222` has no exact components.
        Some("color") => before.space_color(path).is_ok_and(|c| {
            let new = after.space_color(path);
            new.is_ok_and(|n| n.to_css() == c.to_css())
        }),
        Some("dimension") => before
            .dimension(path)
            .is_ok_and(|v| after.dimension(path) == Ok(v)),
        _ => false,
    }
}

/// The value in words, or the token that an alias refers to.
fn shown(set: &TokenSet, token: &Token) -> String {
    match &token.value {
        Json::String(s) if token_ref(s).is_some() => s.clone(),
        value => text(set, &token.path).unwrap_or_else(|_| value.to_string()),
    }
}

/// Adds what uses the removed tokens. One that another file has as well is still
/// there, so nothing is missing.
fn find_uses(project: &Project, replaced: &[PathBuf], removed: &mut [TokenChange]) {
    if removed.is_empty() {
        return;
    }
    let gone: BTreeSet<String> = removed.iter().map(|r| r.path.clone()).collect();
    let stays = |t: &&Token| !replaced.contains(&tidy(&t.file));
    let elsewhere: BTreeSet<&String> = project
        .every_token()
        .filter(stays)
        .map(|t| &t.path)
        .collect();
    // Looking up each one is slow, and few of them are used.
    let mut named = BTreeSet::new();
    let screens = project.screens.values().map(|s| to_json(&s.doc));
    let components = project.components.values().map(|c| to_json(&c.doc));
    let templates = project.templates.values().map(|t| to_json(&t.doc));
    for doc in screens.chain(components).chain(templates) {
        named.extend(aliases(&doc).into_iter().map(str::to_owned));
    }
    for token in project.every_token().filter(stays) {
        named.extend(aliases(&token.value).into_iter().map(str::to_owned));
    }
    for token in removed {
        // A value for a mode goes, and the token stays.
        if token.mode.is_some() || elsewhere.contains(&token.path) || !named.contains(&token.path) {
            continue;
        }
        let uses = token_usages(project, &token.path);
        let places = uses.uses.iter().map(|u| {
            let kind = match u.kind {
                PlaceKind::Screen => "screen",
                PlaceKind::Component => "component",
                PlaceKind::Template => "template",
            };
            format!("{kind} {}", u.id)
        });
        let tokens = uses
            .tokens
            .iter()
            .filter(|t| !gone.contains(*t) && elsewhere.contains(t))
            .map(|t| format!("token {t}"));
        token.used_by = places.chain(tokens).collect();
    }
}

fn to_json<T: Serialize>(doc: &T) -> Json {
    serde_json::to_value(doc).expect("documents always serialize")
}
