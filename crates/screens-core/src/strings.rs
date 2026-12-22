//! Strings that layers refer to by id, with one file per language in
//! `strings/`, in the Application Resource Bundle (ARB) format:
//! <https://github.com/google/app-resource-bundle/wiki/ApplicationResourceBundleSpecification>
//!
//! A layer says `"text": "{strings.settings_title}"`. The source language's
//! file has the text it shows; the others hold translations of it.

use crate::diagnostic::Diagnostic;
use crate::project::{MANIFEST_FILE, rel, to_canonical_json};
use serde_json::{Map, Value};
use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

/// The folder, in the project, that holds the string files.
pub const STRINGS_DIR: &str = "strings";
/// How a string file's name ends.
pub const STRINGS_SUFFIX: &str = ".arb";
/// The source language when `sourceLocale` in `screens.json` is not set.
pub const DEFAULT_LOCALE: &str = "en";

const REF: &str = "{strings.";
/// How many ids a message names before it only counts them.
const NAMED: usize = 5;

/// One language's strings.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct StringFile {
    /// Path relative to the project root, with forward slashes.
    pub path: String,
    /// The text of each string, by id.
    pub texts: BTreeMap<String, String>,
    /// The attributes of each string, such as `description`, from its `@` key.
    pub attributes: BTreeMap<String, Map<String, Value>>,
}

/// Every string of a project, in every language it has.
#[derive(Clone, Debug, PartialEq)]
pub struct Strings {
    /// The language the design is written in.
    pub source_locale: String,
    /// By locale, as a language tag such as `pt-BR`.
    pub files: BTreeMap<String, StringFile>,
}

impl Default for Strings {
    fn default() -> Self {
        Strings {
            source_locale: DEFAULT_LOCALE.into(),
            files: BTreeMap::new(),
        }
    }
}

impl Strings {
    /// The source language's file, which has every string there is.
    pub fn source(&self) -> Option<&StringFile> {
        self.files.get(&self.source_locale)
    }

    /// Puts the source text in place of each `{strings.id}` in `text`, and
    /// gives the ids there is no string for, which stay as they are written.
    pub fn fill<'t>(&self, text: &'t str) -> (Cow<'t, str>, Vec<String>) {
        let mut out = String::new();
        let mut unknown = Vec::new();
        let mut rest = text;
        while let Some(at) = rest.find(REF) {
            let (before, found) = rest.split_at(at);
            let Some(end) = found.find('}') else { break };
            let id = &found[REF.len()..end];
            out.push_str(before);
            match self.source().and_then(|f| f.shown(id)) {
                Some(shown) => out.push_str(&shown),
                None => {
                    unknown.push(id.to_owned());
                    out.push_str(&found[..=end]);
                }
            }
            rest = &found[end + 1..];
        }
        if out.is_empty() && unknown.is_empty() && rest.len() == text.len() {
            return (Cow::Borrowed(text), unknown);
        }
        out.push_str(rest);
        (Cow::Owned(out), unknown)
    }

    /// Problems in how the languages fit together: strings with no
    /// translation, translations of text that has changed since, and
    /// translations of strings that do not exist.
    pub fn check(&self) -> Vec<Diagnostic> {
        let mut diags = Vec::new();
        for file in self.files.values() {
            let plural = file.texts.iter().filter(|(_, t)| is_icu(t));
            push(
                &mut diags,
                "string-unsupported",
                file,
                plural.map(|(id, _)| id.as_str()).collect(),
                "with plurals or other ICU syntax, shown as written",
            );
        }
        let Some(source) = self.source() else {
            if let Some(any) = self.files.values().next() {
                diags.push(
                    Diagnostic::error(
                        "string-file",
                        format!(
                            "there is no {STRINGS_DIR}/{}{STRINGS_SUFFIX}, the source language; add it, or set `sourceLocale` in {MANIFEST_FILE}",
                            self.source_locale
                        ),
                    )
                    .in_file(&any.path),
                );
            }
            return diags;
        };
        for (locale, file) in &self.files {
            if *locale == self.source_locale {
                continue;
            }
            // `en-GB` lists only what it changes when the source is `en`.
            let variant = locale
                .strip_prefix(&self.source_locale)
                .is_some_and(|rest| rest.starts_with('-'));
            let has = |id: &str| variant || self.chain(locale).any(|f| f.texts.contains_key(id));
            let missing = source.texts.keys().filter(|id| !has(id));
            push(
                &mut diags,
                "string-untranslated",
                file,
                missing.map(String::as_str).collect(),
                "with no translation, shown in the source language",
            );
            let stale = file.texts.keys().filter(|id| {
                let from = file.attributes.get(*id).and_then(|a| a.get("source_text"));
                let from = from.and_then(Value::as_str);
                from.zip(source.texts.get(*id)).is_some_and(|(f, s)| f != s)
            });
            push(
                &mut diags,
                "string-stale",
                file,
                stale.map(String::as_str).collect(),
                "translated from text that has changed since",
            );
            let extra = file
                .texts
                .keys()
                .filter(|id| !source.texts.contains_key(*id));
            push(
                &mut diags,
                "string-extra",
                file,
                extra.map(String::as_str).collect(),
                &format!("that {} does not have", source.path),
            );
        }
        diags
    }

    /// The files a locale's text can come from before the source: its own,
    /// then those of wider locales, such as `pt` for `pt-BR`.
    fn chain<'a>(&'a self, locale: &'a str) -> impl Iterator<Item = &'a StringFile> {
        std::iter::successors(Some(locale), |l| Some(l.rsplit_once('-')?.0))
            .filter(|l| *l != self.source_locale)
            .filter_map(|l| self.files.get(l))
    }
}

impl StringFile {
    /// A string's text as a design shows it: a placeholder such as `{name}`
    /// is replaced by the `example` its attributes give.
    fn shown(&self, id: &str) -> Option<String> {
        let mut text = self.texts.get(id)?.clone();
        if is_icu(&text) {
            return Some(text);
        }
        let placeholders = self.attributes.get(id).and_then(|a| a.get("placeholders"));
        let mut out = String::new();
        // One pass, so an example with braces in it is not read again.
        while let Some(open) = text.find('{') {
            let Some(len) = text[open..].find('}') else {
                break;
            };
            let close = open + len;
            let example = placeholders
                .and_then(|p| p.get(&text[open + 1..close])?.get("example"))
                .and_then(Value::as_str);
            out.push_str(&text[..open]);
            out.push_str(example.unwrap_or(&text[open..=close]));
            text.drain(..=close);
        }
        out.push_str(&text);
        Some(out)
    }
}

/// One warning for all the strings of a file with the same problem.
fn push(diags: &mut Vec<Diagnostic>, code: &str, file: &StringFile, ids: Vec<&str>, what: &str) {
    if ids.is_empty() {
        return;
    }
    let count = match ids.len() {
        1 => "1 string".to_owned(),
        n => format!("{n} strings"),
    };
    let mut named = ids[..ids.len().min(NAMED)].join(", ");
    if ids.len() > NAMED {
        named.push_str(&format!(" and {} more", ids.len() - NAMED));
    }
    diags.push(Diagnostic::warning(code, format!("{count} {what}: {named}")).in_file(&file.path));
}

/// Whether a text uses ICU syntax beyond a plain placeholder, such as
/// `{count, plural, one{# item} other{# items}}`.
fn is_icu(text: &str) -> bool {
    text.split('{').skip(1).any(|part| {
        let name = part.split([',', '}', '{']).next().unwrap_or_default();
        let rest = part[name.len()..].strip_prefix(',').unwrap_or_default();
        let kind = rest.split([',', '}']).next().unwrap_or_default().trim();
        matches!(
            kind,
            "plural"
                | "select"
                | "selectordinal"
                | "number"
                | "date"
                | "time"
                | "spellout"
                | "ordinal"
                | "duration"
        )
    })
}

/// Whether a field's value is a reference to a string.
pub fn is_string_ref(text: &str) -> bool {
    crate::model::token_ref(text).is_some_and(|r| r.starts_with("strings."))
}

/// `pt_BR` and `pt-BR` are the same locale; Screens writes the second.
fn tag(locale: &str) -> String {
    locale.replace('_', "-")
}

fn is_tag(locale: &str) -> bool {
    let mut parts = locale.split('-');
    let language = parts.next().unwrap_or_default();
    (2..=8).contains(&language.len())
        && language.chars().all(|c| c.is_ascii_alphabetic())
        && parts.all(|p| (1..=8).contains(&p.len()) && p.chars().all(|c| c.is_ascii_alphanumeric()))
}

/// Letters, digits, `_`, `-` and `.`, so an id reads the same in a reference.
fn is_id(id: &str) -> bool {
    !id.is_empty()
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'))
}

/// Reads every string file. Problems are reported and what can be read is
/// kept, so one mistake does not take a whole language away.
pub(crate) fn load(
    root: &std::path::Path,
    files: Vec<PathBuf>,
    source_locale: Option<&str>,
    diags: &mut Vec<Diagnostic>,
) -> Strings {
    let mut strings = Strings {
        source_locale: tag(source_locale.unwrap_or(DEFAULT_LOCALE)),
        files: BTreeMap::new(),
    };
    if !is_tag(&strings.source_locale) {
        let message = format!(
            "`sourceLocale` `{}` is not a language tag such as `en` or `pt-BR`",
            strings.source_locale
        );
        diags.push(Diagnostic::error("bad-value", message).in_file(MANIFEST_FILE));
    }
    for file in files {
        let path = rel(root, &file);
        let mut error = |message: String| {
            diags.push(Diagnostic::error("string-file", message).in_file(&path));
        };
        let name = file.file_name().and_then(|n| n.to_str());
        let stem = name.and_then(|n| n.strip_suffix(STRINGS_SUFFIX));
        let locale = tag(stem.unwrap_or_default());
        if !is_tag(&locale) {
            error("name the file after its language, such as `de.arb` or `pt-BR.arb`".into());
            continue;
        }
        let doc = std::fs::read_to_string(&file).map_err(|e| e.to_string());
        let doc = doc.and_then(|t| serde_json::from_str(&t).map_err(|e| e.to_string()));
        let doc: Map<String, Value> = match doc {
            Ok(doc) => doc,
            Err(e) => {
                error(e);
                continue;
            }
        };
        if let Some(other) = strings.files.get(&locale) {
            error(format!("{} is for the same language", other.path));
            continue;
        }
        let mut read = StringFile {
            path: path.clone(),
            ..StringFile::default()
        };
        let mut says = None;
        for (key, value) in doc {
            if let Some(global) = key.strip_prefix("@@") {
                if global == "locale" {
                    says = value.as_str().map(tag);
                }
            } else if let Some(id) = key.strip_prefix('@') {
                match value {
                    Value::Object(attributes) => {
                        read.attributes.insert(id.to_owned(), attributes);
                    }
                    _ => error(format!("`{key}` must be an object")),
                }
            } else if !is_id(&key) {
                error(format!(
                    "`{key}` is not a string id; use letters, digits, `_`, `-` and `.`"
                ));
            } else if let Value::String(text) = value {
                read.texts.insert(key, text);
            } else {
                error(format!("`{key}` must be text"));
            }
        }
        if let Some(says) = says.filter(|s| !s.eq_ignore_ascii_case(&locale)) {
            let message =
                format!("`@@locale` is `{says}`, but the file name says `{locale}`, which is used");
            diags.push(Diagnostic::warning("string-locale", message).in_file(&path));
        }
        strings.files.insert(locale, read);
    }
    strings
}

/// A string file as Screens writes it: what is about the whole file first,
/// then each string by id with its attributes after it. Two people adding
/// strings then rarely change the same lines.
pub fn canonical(doc: &Map<String, Value>) -> String {
    let mut out = Map::new();
    for (key, value) in doc.iter().filter(|(k, _)| k.starts_with("@@")) {
        out.insert(key.clone(), value.clone());
    }
    let ids: BTreeSet<&str> = doc
        .keys()
        .filter(|k| !k.starts_with("@@"))
        .map(|k| k.strip_prefix('@').unwrap_or(k))
        .collect();
    for id in ids {
        for key in [id.to_owned(), format!("@{id}")] {
            if let Some(value) = doc.get(&key) {
                out.insert(key, value.clone());
            }
        }
    }
    to_canonical_json(&out)
}
