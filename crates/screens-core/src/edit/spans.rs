//! Giving part of a text layer a look of its own, or taking it away. Both
//! change the layer's `spans` and the marks in its text, which can be in a
//! string file.

use super::strings::rewrite_string;
use super::{
    At, EditError, all_overrides, check_editable, find, set_field, set_field_at, set_strings,
    stored_value, with_screen,
};
use crate::model::{Node, Span};
use crate::project::Project;
use crate::spans::{is_name, link_id, read, without};
use crate::strings::{is_string_ref, string_ids};
use serde_json::Value as Json;
use std::collections::{BTreeMap, BTreeSet};

fn invalid(field: &str, reason: impl Into<String>) -> EditError {
    EditError::Invalid {
        field: field.into(),
        reason: reason.into(),
    }
}

/// The words of a text layer to mark.
#[derive(Clone, Copy, Debug)]
pub struct Words<'a> {
    /// As they are written in the text.
    pub words: &'a str,
    /// Which of the places that have them, from 0.
    pub nth: usize,
    /// The language to mark them in, when the text is a string. `None` is the
    /// source language.
    pub locale: Option<&'a str>,
}

/// Marks some words of a text layer and gives them a look, or makes them a
/// link. Returns the span's name: `name`, or else one made from the words. A
/// name the layer has keeps its look when `span` is `None`, to mark more words
/// with it or the same ones in another language.
///
/// The marks go in the text shown at `at`; the look is the base design's, so
/// it is the same everywhere.
pub fn add_span<'a>(
    project: &mut Project,
    screen_id: &str,
    node_id: &str,
    words: Words,
    name: Option<&str>,
    span: Option<Span>,
    at: impl Into<At<'a>>,
) -> Result<String, EditError> {
    check_editable(node_id)?;
    let at = at.into();
    let (own, value) = stored_value(project, screen_id, node_id, "text", at)?;
    let at = if own { at } else { At::Base };
    let node = layer(project, screen_id, node_id)?;
    let Json::String(stored) = value else {
        return Err(invalid("node", format!("`{node_id}` has no text")));
    };
    let string = is_string_ref(&stored).then(|| string_ids(&stored).next());
    let string = string.flatten().map(str::to_owned);
    let text = match &string {
        None => stored,
        Some(id) => {
            let strings = &project.strings;
            let file = strings
                .files
                .get(words.locale.unwrap_or(&strings.source_locale));
            let text = file.and_then(|f| f.texts.get(id));
            text.cloned().ok_or_else(|| {
                let reason = format!("the string `{id}` has no text in that language");
                invalid("words", reason)
            })?
        }
    };

    let known = |name: &str| node.spans.contains_key(name);
    let name = match name {
        Some(name) if !is_name(name) => {
            let reason = format!("`{name}` must be a letter, then letters, digits, `-` and `_`");
            return Err(invalid("name", reason));
        }
        Some(name) => name.to_owned(),
        None => new_name(words.words, &known),
    };
    if span.is_none() && !known(&name) {
        return Err(invalid(
            "span",
            format!("`{name}` is new, so say how it looks"),
        ));
    }
    if words.words.trim().is_empty() {
        return Err(invalid("words", "give some words of the text"));
    }
    let found = text.match_indices(words.words).nth(words.nth);
    let Some((start, _)) = found else {
        let reason = format!("`{}` is not in the text, \"{text}\"", words.words);
        return Err(invalid("words", reason));
    };
    let end = start + words.words.len();
    let marked = format!(
        "{}<{name}>{}</{name}>{}",
        &text[..start],
        words.words,
        &text[end..]
    );
    let mut spans = node.spans.clone();
    if let Some(span) = span {
        spans.insert(name.clone(), span);
    }
    // The marks that were there must still be in pairs, and hold the same.
    let (before, after) = (read(&text, &node.spans), read(&marked, &spans));
    if after.text != before.text || after.parts.len() != before.parts.len() + 1 {
        let reason = format!(
            "`{}` is partly inside another mark; choose words that are all in it, or all outside",
            words.words
        );
        return Err(invalid("words", reason));
    }

    let look = serde_json::to_value(&spans[&name]).expect("spans serialize");
    set_field(project, screen_id, node_id, &format!("spans.{name}"), look)?;
    match string {
        Some(id) => {
            let texts = BTreeMap::from([(id, Some(marked))]);
            set_strings(project, words.locale, &texts, &BTreeMap::new())?;
        }
        None => set_field_at(project, screen_id, node_id, "text", Json::from(marked), at)?,
    }
    Ok(name)
}

/// Takes a span away: its look, its marks in every layout and language, and
/// what the screen says about it as a link. The words stay.
pub fn remove_span(
    project: &mut Project,
    screen_id: &str,
    node_id: &str,
    name: &str,
) -> Result<(), EditError> {
    check_editable(node_id)?;
    let node = layer(project, screen_id, node_id)?;
    if !node.spans.contains_key(name) {
        return Err(invalid("name", format!("`{node_id}` has no span `{name}`")));
    }
    let strings = shown_strings(project, screen_id, &node);
    // Another layer can show the string and have the same mark.
    for id in &strings {
        if marks_elsewhere(project, id, name, (screen_id, node_id)) {
            return Err(invalid(
                "name",
                format!(
                    "another layer shows the string `{id}` and has `{name}` too; give one of them a string of its own first"
                ),
            ));
        }
    }
    with_screen(project, screen_id, |screen| {
        let node = find(&mut screen.children, node_id).expect("it was found above");
        node.spans.remove(name);
        node.text = node.text.take().map(|text| without(&text, name));
        for overrides in all_overrides(screen) {
            let Some(fields) = overrides.get_mut(node_id) else {
                continue;
            };
            if let Some(Json::String(text)) = fields.get_mut("text") {
                *text = without(text, name);
            }
            if let Some(Json::Object(spans)) = fields.get_mut("spans") {
                spans.remove(name);
            }
            super::prune(overrides, node_id);
        }
        let link = link_id(node_id, name);
        screen.behavior.layers.remove(&link);
        for state in screen.states.values_mut() {
            state.focus = state.focus.take().filter(|f| *f != link);
        }
        Ok(())
    })?;
    let mut strings = strings.iter();
    strings.try_for_each(|id| rewrite_string(project, id, &|text| without(text, name)))
}

/// The strings a layer's text shows, in any layout or state.
fn shown_strings(project: &Project, screen_id: &str, node: &Node) -> BTreeSet<String> {
    let mut screen = project.screens[screen_id].doc.clone();
    let texts = all_overrides(&mut screen).filter_map(|overrides| {
        let text = overrides.get(&node.id)?.get("text")?;
        Some(text.as_str()?.to_owned())
    });
    let texts: Vec<String> = texts.chain(node.text.clone()).collect();
    let ids = texts.iter().flat_map(|t| string_ids(t));
    ids.map(str::to_owned).collect()
}

/// Whether a layer other than `(screen, node)` shows a string and has a span
/// with this name.
fn marks_elsewhere(project: &Project, id: &str, name: &str, but: (&str, &str)) -> bool {
    fn any(nodes: &[Node], id: &str, name: &str, but: Option<&str>) -> bool {
        nodes.iter().any(|n| {
            let shows = n.text.iter().flat_map(|t| string_ids(t)).any(|s| s == id);
            shows && n.spans.contains_key(name) && but != Some(&n.id)
                || any(&n.children, id, name, but)
        })
    }
    let mut screens = project.screens.iter();
    let mut components = project.components.values();
    screens.any(|(screen, s)| {
        let but = (screen == but.0).then_some(but.1);
        any(&s.doc.children, id, name, but)
    }) || components.any(|c| any(std::slice::from_ref(&c.doc.root), id, name, None))
}

fn layer(project: &Project, screen_id: &str, node_id: &str) -> Result<Node, EditError> {
    let screen = project.screens.get(screen_id);
    let screen = screen.ok_or_else(|| EditError::NoScreen(screen_id.to_owned()))?;
    let mut nodes = screen.doc.children.clone();
    let node = find(&mut nodes, node_id);
    Ok(node
        .ok_or_else(|| EditError::NoNode(node_id.to_owned()))?
        .clone())
}

/// `Terms of Service` → `terms-of-service`, from its first words.
fn new_name(words: &str, taken: &dyn Fn(&str) -> bool) -> String {
    let words = words.split(|c: char| !c.is_ascii_alphanumeric());
    let words = words.filter(|w| !w.is_empty()).take(3);
    let mut base = words.collect::<Vec<_>>().join("-").to_ascii_lowercase();
    if !is_name(&base) {
        base = "part".into();
    }
    let mut name = base.clone();
    let mut n = 2;
    while taken(&name) {
        name = format!("{base}-{n}");
        n += 1;
    }
    name
}
