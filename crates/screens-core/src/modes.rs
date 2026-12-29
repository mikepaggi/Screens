//! Apply Systems modes to Screens projects and report project diagnostics.

use crate::breakpoints::{self, Breakpoint, system_breakpoints};
use crate::diagnostic::Diagnostic;
use crate::model::{Modes, Screen};
use crate::project::Project;
use crate::tokens::{Token, TokenError, TokenSet};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use systems_core::modes::Layer;
pub use systems_core::modes::{Collection, ModeSystem, RESOLVER_SUFFIX, referenced_files};
pub(crate) use systems_core::modes::{aliases, load};
pub use systems_core::paths::tidy;

/// The modes a screen uses: the defaults, then the breakpoint collection by
/// width, then the screen's own.
pub(crate) fn screen_modes(
    project: &Project,
    screen: &Screen,
    breakpoint: Option<&Breakpoint>,
) -> Modes {
    let mut out = at_width(project, screen.width, breakpoint);
    apply(&project.modes, &mut out, &screen.modes);
    out
}

/// The default modes, with that of the breakpoint collection for a width.
pub(crate) fn at_width(project: &Project, width: f64, breakpoint: Option<&Breakpoint>) -> Modes {
    let system = &project.modes;
    let mut out = system.defaults();
    if let Some(c) = system.collections.iter().find(|c| c.by_width) {
        let (all, _) = system_breakpoints(project);
        let widest = all.iter().filter(|b| c.modes.contains(&b.name)).rfind(|b| {
            b.min_width <= width || Some(b.name.as_str()) == breakpoint.map(|b| b.name.as_str())
        });
        if let Some(b) = widest {
            out.insert(c.name.clone(), b.name.clone());
        }
    }
    out
}

/// Puts `modes` over `out`, leaving out what the design system does not have.
pub(crate) fn apply(system: &ModeSystem, out: &mut Modes, modes: &Modes) {
    for (collection, mode) in modes {
        if system.problem(collection, mode).is_none() {
            out.insert(collection.clone(), mode.clone());
        }
    }
}

impl Project {
    /// The tokens as they are in `modes`. Collections left out, or set to
    /// something they don't have, use their default.
    pub fn tokens_in(&self, modes: &Modes) -> Arc<TokenSet> {
        if self.modes.collections.is_empty() {
            self.tokens.clone()
        } else {
            self.modes.tokens(modes)
        }
    }

    /// Every token as each file has it, so once for each mode that changes it.
    pub(crate) fn every_token(&self) -> impl Iterator<Item = &Token> {
        self.modes.every_token(&self.tokens)
    }
}

/// The tokens that a mode gives a value, not counting what `file` has.
pub(crate) fn changed_without(
    project: &Project,
    collection: &str,
    mode: &str,
    file: &Path,
) -> BTreeSet<String> {
    let Some(resolver) = &project.modes.file else {
        return BTreeSet::new();
    };
    systems_core::modes::changed_without(
        &project.root.join(resolver),
        breakpoints::group(project),
        collection,
        mode,
        file,
    )
    .unwrap_or_default()
}

// MARK: Checking the tokens

/// Problems with the collections themselves: tokens some modes lack, ones that
/// change type, and aliases that break, with the mode each shows up in.
/// Nothing is checked in a project without a resolver.
pub fn check(project: &Project) -> Vec<Diagnostic> {
    let system = &project.modes;
    let Some(resolver) = &system.file else {
        return Vec::new();
    };
    let mut diags = Vec::new();
    let rel = |file: &Path| {
        let root = tidy(&project.root);
        crate::project::rel(&root, file)
    };
    let group = breakpoints::group(project);

    // The type and scopes each token has where it is first defined.
    let mut kinds: HashMap<&str, &str> = HashMap::new();
    let mut scopes: HashMap<&str, Option<&Vec<String>>> = HashMap::new();
    for layer in system.layers() {
        let sets: Vec<(Option<(&Collection, &str)>, &TokenSet)> = match layer {
            Layer::Set(s) => vec![(None, s)],
            Layer::Collection(i, modes) => {
                let c = &system.collections[*i];
                let name = |m: usize| Some((c, c.modes[m].as_str()));
                modes
                    .iter()
                    .enumerate()
                    .map(|(m, s)| (name(m), s))
                    .collect()
            }
        };
        for (mode, set) in sets {
            for (path, token) in &set.tokens {
                let first = *scopes.entry(path).or_insert(token.scopes.as_ref());
                if let Some((c, m)) = mode
                    && token.scopes.is_some()
                    && first != token.scopes.as_ref()
                {
                    let had =
                        first.map_or("no scopes".to_owned(), |s| format!("[{}]", s.join(", ")));
                    diags.push(
                        Diagnostic::warning(
                            "mode-scope",
                            format!("token `{path}` keeps {had}: a mode can't change its scopes"),
                        )
                        .in_file(rel(&token.file))
                        .in_mode(&c.name, m),
                    );
                }
                let Some(kind) = token.kind.as_deref() else {
                    continue;
                };
                let first = *kinds.entry(path).or_insert(kind);
                if let Some((c, m)) = mode
                    && first != kind
                {
                    diags.push(
                        Diagnostic::error(
                            "mode-type",
                            format!("token `{path}` is a {first} and can't become a {kind}"),
                        )
                        .in_file(rel(&token.file))
                        .in_mode(&c.name, m),
                    );
                }
            }
        }
    }

    for (layer, at) in system.layers().iter().zip(0..) {
        let Layer::Collection(i, modes) = layer else {
            continue;
        };
        let c = &system.collections[*i];
        let paths: BTreeSet<&String> = modes.iter().flat_map(|s| s.tokens.keys()).collect();
        for path in paths {
            let have: Vec<&str> = changed(modes, &c.modes, path);
            let file = modes
                .iter()
                .find_map(|s| s.get(path))
                .map(|t| rel(&t.file))
                .unwrap_or_default();
            if path.strip_prefix(group).is_some_and(|p| p.starts_with('.')) {
                diags.push(
                    Diagnostic::error(
                        "mode-breakpoint",
                        format!("breakpoint token `{path}` can't change by mode"),
                    )
                    .in_file(&file)
                    .in_mode(&c.name, have[0]),
                );
            }
            // Something else gives it a value in the modes that don't.
            let under = system.layers().iter().zip(0..).any(|(l, other)| match l {
                Layer::Set(s) => s.get(path).is_some(),
                Layer::Collection(_, m) => other != at && m.iter().all(|s| s.get(path).is_some()),
            });
            if have.len() < c.modes.len() && !under {
                let without: Vec<&str> = c
                    .modes
                    .iter()
                    .map(String::as_str)
                    .filter(|m| !have.contains(m))
                    .collect();
                diags.push(
                    Diagnostic::warning(
                        "mode-missing",
                        format!(
                            "token `{path}` has no value in `{}` mode {}; give it one there, or in a set",
                            c.name,
                            without.join(", ")
                        ),
                    )
                    .in_file(&file),
                );
            }
        }
        if c.by_width {
            let (known, _) = system_breakpoints(project);
            for m in c.modes.iter().filter(|m| **m != c.default) {
                if !known.iter().any(|b| b.name == *m) {
                    diags.push(
                        Diagnostic::error(
                            "unknown-breakpoint",
                            format!(
                                "`{}` has a mode `{m}`, which is not a breakpoint of the design system",
                                c.name
                            ),
                        )
                        .in_file(resolver),
                    );
                }
            }
        }
    }

    // Aliases and motion values, in the default modes and then with each other mode on its own.
    let defaults = system.defaults();
    let base = token_problems(&project.tokens_in(&defaults), &rel);
    let mut in_base: BTreeMap<&String, Diagnostic> =
        base.iter().map(|(path, d)| (path, d.clone())).collect();
    let mut in_others = Vec::new();
    let mut every = vec![project.tokens_in(&defaults)];
    for c in &system.collections {
        let others: Vec<_> = c
            .modes
            .iter()
            .filter(|m| **m != c.default)
            .map(|m| {
                let mut modes = defaults.clone();
                modes.insert(c.name.clone(), m.clone());
                let tokens = project.tokens_in(&modes);
                let broken = token_problems(&tokens, &rel);
                every.push(tokens);
                (m, broken)
            })
            .collect();
        for (path, d) in &mut in_base {
            if !others.is_empty() && others.iter().all(|(_, found)| !found.contains_key(*path)) {
                d.modes.insert(c.name.clone(), c.default.clone());
            }
        }
        for (m, found) in &others {
            let new = found.iter().filter(|(path, p)| base.get(*path) != Some(p));
            in_others.extend(new.map(|(_, d)| d.clone().in_mode(&c.name, m)));
        }
    }
    diags.extend(in_base.into_values());
    diags.extend(in_others);
    for (file, (count, first)) in values_by_mode(every.iter().map(|t| &**t)) {
        let tokens = match count {
            1 => format!("the token {first} has"),
            n => format!("{n} tokens, such as {first}, have"),
        };
        diags.push(
            Diagnostic::warning(
                "token-value",
                format!("{tokens} a value for each mode, which can't be used; put each mode's values in a file of its own, as a collection"),
            )
            .in_file(rel(&file)),
        );
    }
    diags
}

fn changed<'a>(modes: &[TokenSet], names: &'a [String], path: &str) -> Vec<&'a str> {
    let has = modes.iter().map(|s| s.get(path).is_some());
    has.zip(names)
        .filter(|(has, _)| *has)
        .map(|(_, n)| n.as_str())
        .collect()
}

/// Tokens with a value for each mode in one `$value`, by file: how many, and the
/// first one. One warning for a file, as such a file does it everywhere.
fn values_by_mode<'a>(
    sets: impl Iterator<Item = &'a TokenSet>,
) -> BTreeMap<PathBuf, (usize, String)> {
    let mut found: BTreeMap<&PathBuf, BTreeMap<&str, Vec<&str>>> = BTreeMap::new();
    let sets: Vec<&TokenSet> = sets.collect();
    for token in sets.iter().flat_map(|s| s.tokens.values()) {
        if let Some(modes) = token.modes_in_value() {
            found
                .entry(&token.file)
                .or_default()
                .insert(&token.path, modes);
        }
    }
    found
        .into_iter()
        .map(|(file, tokens)| {
            let (path, modes) = tokens.first_key_value().expect("only files with one");
            let first = format!("`{path}` ({})", modes.join(", "));
            (file.clone(), (tokens.len(), first))
        })
        .collect()
}

/// Tokens whose aliases lead nowhere or in a circle, and motion tokens with a
/// value that can't be used, by path. Nothing uses motion tokens yet, so no
/// other check would find those.
fn token_problems(
    tokens: &TokenSet,
    rel: &impl Fn(&Path) -> String,
) -> BTreeMap<String, Diagnostic> {
    let mut out = BTreeMap::new();
    for (path, token) in &tokens.tokens {
        let refs = aliases(&token.value);
        // A composite's parts are aliases of their own.
        let whole = token.value.is_string();
        let problem = refs.into_iter().find_map(|r| {
            let start = if whole { path.as_str() } else { r };
            tokens.resolve(start).err()
        });
        if let Some(e) = problem {
            let e = match e {
                TokenError::Missing(p) => TokenError::Parse(format!(
                    "token `{path}` refers to `{p}`, which does not exist"
                )),
                e => e,
            };
            let d = Diagnostic::error("token", e.to_string());
            out.insert(path.clone(), d.in_file(rel(&token.file)));
        } else if let Some(why) = tokens.motion_problem(path) {
            let d = Diagnostic::warning(
                "token-motion",
                format!("token `{path}` can't be used: {why}"),
            );
            out.insert(path.clone(), d.in_file(rel(&token.file)));
        }
    }
    out
}
