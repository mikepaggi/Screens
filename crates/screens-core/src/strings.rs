//! Strings that layers refer to by id, with one file per language in
//! `strings/`, in the Application Resource Bundle (ARB) format:
//! <https://github.com/google/app-resource-bundle/wiki/ApplicationResourceBundleSpecification>
//!
//! A layer says `"text": "{strings.settings_title}"`. The source language's
//! file has the text it shows; the others hold translations of it.

use crate::diagnostic::Diagnostic;
use crate::project::{MANIFEST_FILE, Project, rel, to_canonical_json};
use crate::spans::around_marks;
use serde::Serialize;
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

/// A test language made from the source text, never saved. The name is the one
/// Android uses.
pub const PSEUDO_LOCALE: &str = "en-XA";
/// A test language that shows the source text as it is, laid out right to left.
/// Also Android's name.
pub const PSEUDO_RTL_LOCALE: &str = "ar-XB";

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

impl StringFile {
    /// What a document already checked holds.
    pub(crate) fn from_doc(path: String, doc: &Map<String, Value>) -> StringFile {
        let mut file = StringFile {
            path,
            ..StringFile::default()
        };
        for (key, value) in doc {
            match (key.strip_prefix('@'), value) {
                (Some(id), Value::Object(attributes)) => {
                    file.attributes.insert(id.to_owned(), attributes.clone());
                }
                (None, Value::String(text)) => {
                    file.texts.insert(key.clone(), text.clone());
                }
                _ => {}
            }
        }
        file
    }

    /// Whether a translation was made from other text than the source has now.
    fn is_stale(&self, id: &str, source: &StringFile) -> bool {
        let from = self.attributes.get(id).and_then(|a| a.get("source_text"));
        from.and_then(Value::as_str)
            .zip(source.texts.get(id))
            .is_some_and(|(from, now)| from != now)
    }
}

/// A string of the source language, and its translation when one was asked for.
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    pub id: String,
    /// The source text as it is stored, with its placeholders.
    pub text: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub translation: Option<String>,
    /// The wider language the translation is from, such as `pt` for `pt-BR`,
    /// when the language asked for has none of its own.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub from: Option<String>,
    /// What is left to do in the language asked for.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub todo: Option<Todo>,
}

#[derive(Serialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Todo {
    /// It has no translation.
    Untranslated,
    /// The source text changed since it was translated.
    Stale,
}

/// A language a project has a string file for.
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Locale {
    /// Its language tag, such as `pt-BR`.
    pub locale: String,
    /// The language the design is written in.
    pub source: bool,
    pub right_to_left: bool,
}

/// A text with its references to strings replaced.
#[derive(Clone, Debug, PartialEq)]
pub struct Filled<'t> {
    pub text: Cow<'t, str>,
    /// The ids there is no string for, which stay as they are written.
    pub unknown: Vec<String>,
    /// The language of the text when it is not the one asked for, as when it
    /// has no translation.
    pub lang: Option<String>,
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

    /// The languages there are files for, the source first.
    pub fn locales(&self) -> Vec<Locale> {
        let mut all: Vec<Locale> = self
            .files
            .keys()
            .map(|l| Locale {
                locale: l.clone(),
                source: *l == self.source_locale,
                right_to_left: is_right_to_left(l),
            })
            .collect();
        all.sort_by_key(|l| !l.source);
        all
    }

    /// A language to show a design in, as its file names it. It must be the
    /// source, one with a file, [`PSEUDO_LOCALE`] or [`PSEUDO_RTL_LOCALE`].
    pub fn locale(&self, asked: &str) -> Result<String, String> {
        let asked = tag(asked.trim());
        let known = std::iter::once(self.source_locale.as_str())
            .chain(self.files.keys().map(String::as_str))
            .chain([PSEUDO_LOCALE, PSEUDO_RTL_LOCALE]);
        let found = known.clone().find(|l| l.eq_ignore_ascii_case(&asked));
        if let Some(found) = found {
            return Ok(found.to_owned());
        }
        let mut names: Vec<&str> = Vec::new();
        for l in known {
            if !names.contains(&l) {
                names.push(l);
            }
        }
        Err(format!(
            "there is no {STRINGS_DIR}/{asked}{STRINGS_SUFFIX}; the languages are {}",
            names.join(", ")
        ))
    }

    /// A language to write strings in: any but the test ones, named as its file
    /// is when it has one.
    pub fn writable(&self, asked: &str) -> Result<String, String> {
        let asked = tag(asked.trim());
        let same = |l: &&str| l.eq_ignore_ascii_case(&asked);
        if let Some(test) = [PSEUDO_LOCALE, PSEUDO_RTL_LOCALE].iter().find(|l| same(l)) {
            return Err(format!("`{test}` is made from the source text"));
        }
        if !is_tag(&asked) {
            return Err(format!(
                "`{asked}` is not a language tag such as `de` or `pt-BR`"
            ));
        }
        let mut known = std::iter::once(self.source_locale.as_str())
            .chain(self.files.keys().map(String::as_str));
        Ok(known.find(same).unwrap_or(&asked).to_owned())
    }

    /// The file a language has or would have, relative to the project.
    pub fn path_for(&self, locale: &str) -> String {
        match self.files.get(locale) {
            Some(file) => file.path.clone(),
            None => format!("{STRINGS_DIR}/{locale}{STRINGS_SUFFIX}"),
        }
    }

    /// Every string, by id, with its translation into `locale`, which needs no
    /// file yet. A regional language has the wider one's.
    pub fn list(&self, locale: Option<&str>) -> Vec<Entry> {
        let Some(source) = self.source() else {
            return Vec::new();
        };
        let locale = locale.filter(|l| *l != self.source_locale);
        let entry = |(id, text): (&String, &String)| {
            let found = locale.and_then(|l| self.chain(l).find(|(_, f)| f.texts.contains_key(id)));
            let todo = locale.and_then(|l| match found {
                Some((_, f)) => f.is_stale(id, source).then_some(Todo::Stale),
                None => (!self.is_source_variant(l)).then_some(Todo::Untranslated),
            });
            let about = source.attributes.get(id).and_then(|a| a.get("description"));
            Entry {
                id: id.clone(),
                text: text.clone(),
                description: about.and_then(Value::as_str).map(str::to_owned),
                translation: found.map(|(_, f)| f.texts[id].clone()),
                from: found
                    .map(|(l, _)| l.to_owned())
                    .filter(|l| Some(l.as_str()) != locale),
                todo,
            }
        };
        source.texts.iter().map(entry).collect()
    }

    /// Puts its text in place of each `{strings.id}` in `text`, in `locale`
    /// or else the source language. A string with no translation shows the
    /// source text.
    pub fn fill<'t>(&self, text: &'t str, locale: Option<&str>) -> Filled<'t> {
        let pseudo = locale == Some(PSEUDO_LOCALE);
        let mut out = String::new();
        let mut unknown = Vec::new();
        let mut langs = BTreeSet::new();
        let mut rest = text;
        while let Some(at) = rest.find(REF) {
            let (before, found) = rest.split_at(at);
            let Some(end) = found.find('}') else { break };
            let id = &found[REF.len()..end];
            out.push_str(before);
            match self.shown(id, locale) {
                Some((shown, lang)) => {
                    out.push_str(&shown);
                    langs.insert(lang);
                }
                None => {
                    unknown.push(id.to_owned());
                    out.push_str(&found[..=end]);
                }
            }
            rest = &found[end + 1..];
        }
        out.push_str(rest);
        let plain = langs.is_empty() && unknown.is_empty();
        // Before a project has strings, all its text could be translated.
        let shown = if plain && pseudo && self.files.is_empty() {
            langs.insert(PSEUDO_LOCALE);
            Cow::Owned(pseudo_text(text))
        } else if plain {
            Cow::Borrowed(text)
        } else {
            Cow::Owned(out)
        };
        // Numbers and symbols are in no language.
        if langs.is_empty() && shown.chars().any(char::is_alphabetic) {
            langs.insert(self.source_locale.as_str());
        }
        let lang = match (locale, langs.first()) {
            (Some(locale), Some(lang)) if langs.len() == 1 => {
                let same = *lang == locale
                    || *lang == self.source_locale && self.is_source_variant(locale);
                (!same).then(|| (*lang).to_owned())
            }
            _ => None,
        };
        Filled {
            text: shown,
            unknown,
            lang,
        }
    }

    /// A string's text in a language, and the language it is really in.
    fn shown<'a>(&'a self, id: &str, locale: Option<&'a str>) -> Option<(String, &'a str)> {
        let source = self.source()?;
        let text = source.texts.get(id)?;
        if locale == Some(PSEUDO_LOCALE) {
            let text = with_examples(text, &[source], id);
            let text = if is_icu(&text) {
                text
            } else {
                pseudo_text(&text)
            };
            return Some((text, PSEUDO_LOCALE));
        }
        let translated = locale.and_then(|l| {
            self.chain(l)
                .find_map(|(lang, f)| Some((lang, f, f.texts.get(id)?)))
        });
        Some(match translated {
            Some((lang, file, text)) => (with_examples(text, &[file, source], id), lang),
            None => (with_examples(text, &[source], id), &self.source_locale),
        })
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
            let variant = self.is_source_variant(locale);
            let has =
                |id: &str| variant || self.chain(locale).any(|(_, f)| f.texts.contains_key(id));
            let missing = source.texts.keys().filter(|id| !has(id));
            push(
                &mut diags,
                "string-untranslated",
                file,
                missing.map(String::as_str).collect(),
                "with no translation, shown in the source language",
            );
            let stale = file.texts.keys().filter(|id| file.is_stale(id, source));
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

    /// Whether a language is a regional form of the source, as `en-GB` is of
    /// `en`.
    fn is_source_variant(&self, locale: &str) -> bool {
        let rest = locale.strip_prefix(&self.source_locale);
        ![PSEUDO_LOCALE, PSEUDO_RTL_LOCALE].contains(&locale)
            && rest.is_some_and(|r| r.starts_with('-'))
    }

    /// The files a locale's text can come from before the source, with their
    /// locales: its own, then those of wider ones, such as `pt` for `pt-BR`.
    fn chain<'a>(&'a self, locale: &'a str) -> impl Iterator<Item = (&'a str, &'a StringFile)> {
        // `ar-XB` is not Arabic.
        let first = (locale != PSEUDO_RTL_LOCALE).then_some(locale);
        std::iter::successors(first, |l| Some(l.rsplit_once('-')?.0))
            .filter(|l| *l != self.source_locale)
            .filter_map(|l| Some((l, self.files.get(l)?)))
    }
}

/// A text as a design shows it: a placeholder such as `{name}` is replaced by
/// the `example` of the first of `files` to give one.
fn with_examples(text: &str, files: &[&StringFile], id: &str) -> String {
    if is_icu(text) {
        return text.to_owned();
    }
    let example = |name: &str| {
        files.iter().find_map(|f| {
            let placeholders = f.attributes.get(id)?.get("placeholders")?;
            placeholders.get(name)?.get("example")?.as_str()
        })
    };
    let mut out = String::new();
    let mut rest = text;
    // One pass, so an example with braces in it is not read again.
    while let Some(open) = rest.find('{') {
        let Some(len) = rest[open..].find('}') else {
            break;
        };
        let close = open + len;
        out.push_str(&rest[..open]);
        out.push_str(example(&rest[open + 1..close]).unwrap_or(&rest[open..=close]));
        rest = &rest[close + 1..];
    }
    out.push_str(rest);
    out
}

/// Text as [`PSEUDO_LOCALE`] shows it: accented, in brackets and longer, so a
/// person can read it and see what a translation would break. Short text grows
/// most, as it does in translation:
/// <https://www.w3.org/International/articles/article-text-size>.
fn pseudo_text(text: &str) -> String {
    let length = text.trim().chars().count();
    if length == 0 {
        return text.to_owned();
    }
    let growth = match length {
        1..=10 => 1.5,
        11..=20 => 0.9,
        21..=30 => 0.7,
        31..=70 => 0.5,
        _ => 0.3,
    };
    let mut out = String::from("[");
    // What marks a part of the text is not for a translator to change.
    out.push_str(&around_marks(text, |t| t.chars().map(accented).collect()));
    let words = ["one", "two", "three", "four", "five", "six", "seven"];
    let mut words = words.iter().cycle();
    let mut left = (length as f64 * growth).ceil() as usize;
    while left > 0 {
        // Whole words, so lines break where a translation's could.
        let word = words.next().expect("words repeat");
        out.push(' ');
        out.push_str(word);
        left = left.saturating_sub(word.len() + 1);
    }
    out.push(']');
    out
}

fn accented(c: char) -> char {
    const PLAIN: &str = "ACDEGHIJKLNORSTUWYZacdeghijklnorstuwyz";
    const ACCENTED: &str = "ÅÇÐÉĜĤÎĴĶĻÑÖŔŠŢÛŴÝŽåçðéĝĥîĵķļñöŕšţûŵýž";
    let at = PLAIN.chars().position(|p| p == c);
    at.and_then(|i| ACCENTED.chars().nth(i)).unwrap_or(c)
}

/// Whether a language is written right to left, by its script when the tag
/// has one, such as `az-Arab`.
pub fn is_right_to_left(locale: &str) -> bool {
    let is = |part: &str, of: &[&str]| of.iter().any(|o| o.eq_ignore_ascii_case(part));
    let mut parts = locale.split('-');
    let language = parts.next().unwrap_or_default();
    match parts.next().filter(|p| p.len() == 4) {
        Some(script) => is(
            script,
            &[
                "Arab", "Hebr", "Thaa", "Syrc", "Nkoo", "Adlm", "Rohg", "Aran",
            ],
        ),
        None => is(
            language,
            &[
                "ar", "arc", "ckb", "dv", "fa", "he", "iw", "ji", "nqo", "ps", "sd", "ug", "ur",
                "yi",
            ],
        ),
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

/// A reference to a string, as a field holds it.
pub fn string_ref(id: &str) -> String {
    format!("{REF}{id}}}")
}

/// Whether a text has a reference to a string anywhere in it.
pub fn has_string_ref(text: &str) -> bool {
    string_ids(text).next().is_some()
}

/// The ids of the strings a text refers to.
pub fn string_ids(text: &str) -> impl Iterator<Item = &str> {
    let parts = text.split(REF).skip(1);
    parts.filter_map(|part| Some(part.split_once('}')?.0))
}

/// How many places in the design refer to each string: a text, label or prop,
/// at the base design, a breakpoint or a state, in screens, components and templates.
pub fn uses(project: &Project) -> BTreeMap<String, usize> {
    fn count(value: &Value, out: &mut BTreeMap<String, usize>) {
        match value {
            Value::String(text) => {
                for id in string_ids(text) {
                    *out.entry(id.to_owned()).or_default() += 1;
                }
            }
            Value::Array(all) => all.iter().for_each(|v| count(v, out)),
            // What people say about the design is not the design.
            Value::Object(all) => all
                .iter()
                .filter(|(key, _)| *key != "comments")
                .for_each(|(_, v)| count(v, out)),
            _ => {}
        }
    }
    let screens = project.screens.values().chain(project.templates.values());
    let screens = screens.map(|s| {
        let mut doc = s.doc.clone();
        // Notes for the team, which show braces as they are.
        doc.behavior = Default::default();
        for state in doc.states.values_mut() {
            (state.when, state.not_needed) = (None, None);
        }
        serde_json::to_value(doc)
    });
    let components = project.components.values();
    let components = components.map(|c| {
        let mut doc = c.doc.clone();
        doc.states.values_mut().for_each(|s| s.when = None);
        serde_json::to_value(doc)
    });
    let mut out = BTreeMap::new();
    for doc in screens.chain(components) {
        count(&doc.expect("documents always serialize"), &mut out);
    }
    out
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
pub(crate) fn is_id(id: &str) -> bool {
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
