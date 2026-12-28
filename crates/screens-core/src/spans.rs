//! Parts of a text layer with a look of their own, and links in it.
//!
//! The text has marks, `Agree to the <terms>Terms</terms>`, and the layer's
//! `spans` say what each name looks like. Only names listed there are marks,
//! so any other `<` is plain text. The marks are part of the text, so a
//! translation can put them around other words, in another order.

use crate::diagnostic::Diagnostic;
use crate::model::{Node, Span};
use crate::project::Project;
use crate::strings::string_ids;
use std::borrow::Cow;
use std::collections::BTreeMap;
use std::ops::Range;

/// A text without its marks, and what they are around.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Marked {
    pub text: String,
    /// The name of each mark and the bytes of `text` in it, one around others
    /// before those.
    pub parts: Vec<(String, Range<usize>)>,
    /// Marks with no partner, as written. They stay in `text`.
    pub alone: Vec<String>,
}

/// A mark in a text: `<name>` or `</name>`.
struct Mark<'t> {
    at: Range<usize>,
    name: &'t str,
    closes: bool,
}

/// Whether a span can have this name: a letter, then letters, digits, `_` and
/// `-`.
pub fn is_name(name: &str) -> bool {
    name.starts_with(|c: char| c.is_ascii_alphabetic())
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-'))
}

/// Everything that is written like a mark, in order.
fn marks(text: &str) -> impl Iterator<Item = Mark<'_>> {
    text.match_indices('<').filter_map(|(start, _)| {
        let inner = &text[start + 1..];
        let inner = &inner[..inner.find('>')?];
        let name = inner.strip_prefix('/').unwrap_or(inner);
        is_name(name).then(|| Mark {
            at: start..start + inner.len() + 2,
            name,
            closes: inner.starts_with('/'),
        })
    })
}

/// Takes the marks of a layer's `spans` out of its text.
pub fn read(text: &str, spans: &BTreeMap<String, Span>) -> Marked {
    if spans.is_empty() {
        return Marked {
            text: text.to_owned(),
            ..Marked::default()
        };
    }
    let marks: Vec<Mark> = marks(text).filter(|m| spans.contains_key(m.name)).collect();
    // The mark that closes each one. One left open inside another that closes
    // has no partner.
    let mut partner: Vec<Option<usize>> = vec![None; marks.len()];
    let mut open: Vec<usize> = Vec::new();
    for (i, mark) in marks.iter().enumerate() {
        if !mark.closes {
            open.push(i);
        } else if let Some(at) = open.iter().rposition(|&o| marks[o].name == mark.name) {
            partner[open[at]] = Some(i);
            partner[i] = Some(open[at]);
            open.truncate(at);
        }
    }
    let mut out = Marked::default();
    let mut starts: Vec<usize> = vec![0; marks.len()];
    let mut from = 0;
    for (i, mark) in marks.iter().enumerate() {
        out.text.push_str(&text[from..mark.at.start]);
        from = mark.at.end;
        match partner[i] {
            None => {
                let written = &text[mark.at.clone()];
                out.text.push_str(written);
                out.alone.push(written.to_owned());
            }
            Some(_) if !mark.closes => {
                // Its end is not known yet, but its place in the list is.
                starts[i] = out.parts.len();
                let here = out.text.len();
                out.parts.push((mark.name.to_owned(), here..here));
            }
            Some(opened) => out.parts[starts[opened]].1.end = out.text.len(),
        }
    }
    out.text.push_str(&text[from..]);
    out
}

/// `text` with `change` made to all of it but what is written like a mark.
pub(crate) fn around_marks(text: &str, mut change: impl FnMut(&str) -> String) -> String {
    let mut out = String::new();
    let mut from = 0;
    for mark in marks(text) {
        out.push_str(&change(&text[from..mark.at.start]));
        out.push_str(&text[mark.at.clone()]);
        from = mark.at.end;
    }
    out.push_str(&change(&text[from..]));
    out
}

/// `text` without the marks named `name`. The words in them stay.
pub fn without(text: &str, name: &str) -> String {
    read(text, &BTreeMap::from([(name.to_owned(), Span::default())])).text
}

/// The id of a link in a text layer, as `behavior`, `focus` and the reading
/// order have it.
pub fn link_id(layer: &str, name: &str) -> String {
    format!("{layer}/{name}")
}

/// Checks a layer's `spans` against its text, in every language it has.
/// Whether the marks shown are in pairs is checked as the text is resolved,
/// since components fill theirs in.
pub(crate) fn check(project: &Project, node: &Node) -> Vec<Diagnostic> {
    let mut diags = Vec::new();
    for name in node.spans.keys().filter(|n| !is_name(n)) {
        diags.push(Diagnostic::error(
            "bad-value",
            format!(
                "`spans`: `{name}` can't be a name; use a letter, then letters, digits, `-` and `_`"
            ),
        ));
    }
    let Some(text) = &node.text else {
        return diags;
    };
    // What a prop holds is up to each instance.
    if node.spans.is_empty() || text.contains("{props.") {
        return diags;
    }
    let shown = |locale: Option<&str>| -> Cow<str> { project.strings.fill(text, locale).text };
    let source = read(&shown(None), &node.spans);
    let has = |marked: &Marked, name: &str| marked.parts.iter().any(|(n, _)| n == name);
    let marked: Vec<&String> = node
        .spans
        .keys()
        .filter(|name| {
            let found = has(&source, name);
            // One with a lone mark has an error of its own.
            let alone = |m: &String| m.trim_start_matches(['<', '/']) == format!("{name}>");
            if !found && !source.alone.iter().any(alone) && is_name(name) {
                diags.push(Diagnostic::warning(
                    "span-unused",
                    format!("nothing in the text is marked `<{name}>`, so its look is not used"),
                ));
            }
            found
        })
        .collect();
    for (locale, file) in &project.strings.files {
        if *locale == project.strings.source_locale
            || !string_ids(text).any(|id| file.texts.contains_key(id))
        {
            continue;
        }
        let there = read(&shown(Some(locale)), &node.spans);
        let missing: Vec<String> = marked
            .iter()
            .filter(|name| !has(&there, name))
            .map(|name| format!("`<{name}>`"))
            .collect();
        if !missing.is_empty() {
            let what = format!(
                "the translation in {} has no {}…, so that part looks like the rest and is no link",
                file.path,
                missing.join(", ")
            );
            diags.push(Diagnostic::warning("span-untranslated", what).in_locale(locale));
        } else if let Some(mark) = there.alone.first() {
            let what = format!(
                "the translation in {} has a `{mark}` with no partner",
                file.path
            );
            diags.push(Diagnostic::warning("span-untranslated", what).in_locale(locale));
        }
    }
    diags
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spans(names: &[&str]) -> BTreeMap<String, Span> {
        let all = names.iter().map(|n| (n.to_string(), Span::default()));
        all.collect()
    }

    fn parts(marked: &Marked) -> Vec<(&str, &str)> {
        let all = marked.parts.iter();
        all.map(|(n, at)| (n.as_str(), &marked.text[at.clone()]))
            .collect()
    }

    #[test]
    fn only_listed_names_are_marks() {
        let text = "a < b, <b>é</b> and <i>c</i> <b>d</b>";
        let m = read(text, &spans(&["b"]));
        assert_eq!(m.text, "a < b, é and <i>c</i> d");
        assert_eq!(parts(&m), [("b", "é"), ("b", "d")]);
        assert!(m.alone.is_empty());
        assert_eq!(read(text, &spans(&[])).text, text);
    }

    #[test]
    fn marks_can_be_in_each_other() {
        let m = read("<a>one <b>two</b></a>", &spans(&["a", "b"]));
        assert_eq!(parts(&m), [("a", "one two"), ("b", "two")]);
        let m = read("<a>x<a>y</a></a>", &spans(&["a"]));
        assert_eq!(parts(&m), [("a", "xy"), ("a", "y")]);
    }

    #[test]
    fn a_mark_without_a_partner_stays_in_the_text() {
        let both = spans(&["a", "b"]);
        let m = read("<a>one <b>two</a> three</b>", &both);
        assert_eq!(m.text, "one <b>two three</b>");
        assert_eq!(parts(&m), [("a", "one <b>two")]);
        assert_eq!(m.alone, ["<b>", "</b>"]);
        assert_eq!(read("x</a>", &both).alone, ["</a>"]);
        assert_eq!(read("x<a", &both).text, "x<a");
    }
}
