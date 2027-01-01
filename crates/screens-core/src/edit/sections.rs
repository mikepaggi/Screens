//! Making, changing, moving and removing sections. A screen is in one section
//! at most, so adding it to one takes it out of any other.

use super::{EditError, check_id};
use crate::model::{FORMAT_VERSION, Section, SectionNote};
use crate::project::{Loaded, Project, SECTIONS_DIR, to_canonical_json};
use serde::{Deserialize, Deserializer};
use std::collections::{BTreeMap, BTreeSet};

/// What to change in a section. What is left out stays as it is.
#[derive(Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct SectionChange {
    pub name: Option<String>,
    /// Screens in a row; `Some(None)` leaves it to the design tool.
    #[serde(deserialize_with = "given")]
    pub columns: Option<Option<u32>>,
    /// Screens to put in the section, out of any other.
    pub add: Vec<String>,
    /// Screens to take out of it. Their files stay.
    pub remove: Vec<String>,
    /// Notes to add or change, by id; `None` deletes one.
    pub notes: BTreeMap<String, Option<NoteChange>>,
    /// A note to add, which gets an id of its own.
    pub add_note: Option<NoteChange>,
}

/// What to change in a note. A new one needs `text`.
#[derive(Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase", default, deny_unknown_fields)]
pub struct NoteChange {
    pub text: Option<String>,
    /// The screen it follows; `Some(None)` puts it before the first one.
    #[serde(deserialize_with = "given")]
    pub after: Option<Option<String>>,
}

/// Tells a field that is `null` from one that is left out.
fn given<'de, T: Deserialize<'de>, D: Deserializer<'de>>(d: D) -> Result<Option<T>, D::Error> {
    T::deserialize(d).map(Some)
}

fn invalid(field: &str, reason: impl Into<String>) -> EditError {
    EditError::Invalid {
        field: field.into(),
        reason: reason.into(),
    }
}

/// Makes a section with a name and the screens to `add`, and returns its id.
/// Without an `id`, it gets one from its name, such as `onboarding-flow`.
pub fn new_section(
    project: &mut Project,
    id: Option<&str>,
    change: &SectionChange,
) -> Result<String, EditError> {
    let name = change.name.as_deref().unwrap_or_default();
    let file = |id: &str| format!("{SECTIONS_DIR}/{id}.json");
    let taken =
        |id: &str| project.sections.contains_key(id) || project.root.join(file(id)).exists();
    let id = match id {
        Some(id) => {
            check_id(id)?;
            if taken(id) {
                return Err(invalid("id", format!("a section `{id}` already exists")));
            }
            id.to_owned()
        }
        None => {
            let base = id_from(name);
            let more = (2..).map(|n| format!("{base}-{n}"));
            let mut ids = std::iter::once(base.clone()).chain(more);
            ids.find(|id| !taken(id)).expect("numbers never run out")
        }
    };
    let section = Section {
        format: FORMAT_VERSION.into(),
        id: id.clone(),
        name: String::new(),
        screens: Default::default(),
        columns: None,
        notes: BTreeMap::new(),
    };
    let path = file(&id);
    change_section(project, Loaded { path, doc: section }, change)?;
    Ok(id)
}

/// `Onboarding flow` as `onboarding-flow`.
fn id_from(name: &str) -> String {
    let words: Vec<String> = name
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_ascii_lowercase)
        .collect();
    if words.is_empty() {
        "section".into()
    } else {
        words.join("-")
    }
}

/// Renames a section, or changes its screens, notes or columns. A note whose
/// screen leaves goes after the screen before that one.
pub fn set_section(
    project: &mut Project,
    id: &str,
    change: &SectionChange,
) -> Result<(), EditError> {
    let section = find(project, id)?.clone();
    change_section(project, section, change)
}

fn find<'a>(project: &'a Project, id: &str) -> Result<&'a Loaded<Section>, EditError> {
    let section = project.sections.get(id);
    section.ok_or_else(|| EditError::NoSection(id.to_owned()))
}

fn change_section(
    project: &mut Project,
    mut section: Loaded<Section>,
    change: &SectionChange,
) -> Result<(), EditError> {
    let order = project.screen_order();
    let doc = &mut section.doc;
    if let Some(name) = &change.name {
        doc.name = name.trim().to_owned();
    }
    if doc.name.is_empty() {
        return Err(invalid("name", "a section needs a name"));
    }
    if let Some(columns) = change.columns {
        if columns == Some(0) {
            return Err(invalid("columns", "must be at least 1"));
        }
        doc.columns = columns;
    }
    for screen in &change.remove {
        if !doc.screens.contains(screen) {
            let reason = format!("`{screen}` is not in the section `{}`", doc.id);
            return Err(invalid("remove", reason));
        }
        take_out(project, doc, screen, &order);
    }
    let mut others: BTreeMap<String, Loaded<Section>> = BTreeMap::new();
    for screen in &change.add {
        if !project.screens.contains_key(screen) {
            return Err(EditError::NoScreen(screen.clone()));
        }
        doc.screens.insert(screen.clone());
        for (id, other) in &project.sections {
            if *id != doc.id && other.doc.screens.contains(screen) {
                let other = others.entry(id.clone()).or_insert_with(|| other.clone());
                take_out(project, &mut other.doc, screen, &order);
            }
        }
    }
    for (id, note) in &change.notes {
        change_note(doc, id, note.as_ref())?;
    }
    if let Some(note) = &change.add_note {
        let more = (2..).map(|n| format!("note-{n}"));
        let mut ids = std::iter::once("note".to_owned()).chain(more);
        let id = ids.find(|id| !doc.notes.contains_key(id));
        change_note(doc, &id.expect("numbers never run out"), Some(note))?;
    }
    others.into_values().try_for_each(|s| save(project, s))?;
    save(project, section)
}

fn change_note(
    section: &mut Section,
    id: &str,
    change: Option<&NoteChange>,
) -> Result<(), EditError> {
    let old = section.notes.get(id);
    let Some(change) = change else {
        return match section.notes.remove(id) {
            Some(_) => Ok(()),
            None => Err(invalid("notes", format!("there is no note `{id}`"))),
        };
    };
    if old.is_none() {
        check_id(id)?;
    }
    let text = change.text.clone().or(old.map(|n| n.text.clone()));
    let text = text.filter(|t| !t.trim().is_empty());
    let text = text.ok_or_else(|| invalid("notes", format!("note `{id}` needs `text`")))?;
    let after = match &change.after {
        Some(Some(screen)) if !section.screens.contains(screen) => {
            let reason = format!("`{id}` can't be after `{screen}`, which is not in the section");
            return Err(invalid("notes", reason));
        }
        Some(after) => after.clone(),
        None => old.and_then(|n| n.after.clone()),
    };
    let note = SectionNote { text, after };
    section.notes.insert(id.to_owned(), note);
    Ok(())
}

/// Takes a screen out of a section. Notes after it keep their place in the
/// reading order, after the screen before it.
fn take_out(project: &Project, section: &mut Section, screen: &str, order: &[String]) {
    let shown = project.in_order(&section.screens, order);
    let at = shown.iter().position(|id| id == screen);
    let before = at.and_then(|at| at.checked_sub(1)).map(|i| &shown[i]);
    move_notes(section, screen, before);
    section.screens.remove(screen);
}

fn move_notes(section: &mut Section, from: &str, to: Option<&String>) {
    for note in section.notes.values_mut() {
        if note.after.as_deref() == Some(from) {
            note.after = to.cloned();
        }
    }
}

/// Puts the production screen that an exploration replaces in its place, for
/// [`super::promote`]. A screen that has a section stays in that one.
pub(super) fn replace_in_sections(
    project: &mut Project,
    exploration: &str,
    screen: &str,
) -> Result<(), EditError> {
    let order = project.screen_order();
    let keeps = match project.section_of(screen) {
        Some(section) => Some(section.doc.id.clone()),
        None => project.section_of(exploration).map(|s| s.doc.id.clone()),
    };
    let listed = project.sections.values();
    let listed: Vec<_> = listed
        .filter(|s| s.doc.screens.contains(exploration))
        .cloned()
        .collect();
    for mut section in listed {
        let doc = &mut section.doc;
        if keeps.as_ref() == Some(&doc.id) {
            doc.screens.insert(screen.to_owned());
            move_notes(doc, exploration, Some(&screen.to_owned()));
        }
        take_out(project, doc, exploration, &order);
        save(project, section)?;
    }
    Ok(())
}

/// Takes a screen that is deleted out of every section that lists it.
pub(super) fn take_out_of_sections(project: &mut Project, screen: &str) -> Result<(), EditError> {
    let order = project.screen_order();
    let listed = project.sections.values();
    let listed: Vec<_> = listed
        .filter(|s| s.doc.screens.contains(screen))
        .cloned()
        .collect();
    for mut section in listed {
        take_out(project, &mut section.doc, screen, &order);
        save(project, section)?;
    }
    Ok(())
}

/// Deletes a section with its notes. Its screens stay in the project.
pub fn remove_section(project: &mut Project, id: &str) -> Result<(), EditError> {
    let path = find(project, id)?.path.clone();
    project.remove_file(&path)?;
    project.sections.remove(id);
    Ok(())
}

/// Moves a section by moving its production screens together in the project's
/// screen order, the first of them to `index` among the others.
pub fn reorder_section(project: &mut Project, id: &str, index: usize) -> Result<(), EditError> {
    let Some(mut screens) = project.section(id).map(|s| s.screens) else {
        return Err(EditError::NoSection(id.to_owned()));
    };
    screens.retain(|s| project.is_production(s));
    if screens.is_empty() {
        let reason = format!("`{id}` has no production screens, so it has no place in the order");
        return Err(invalid("section", reason));
    }
    let mut order = project.screen_order();
    order.retain(|s| !screens.contains(s));
    let at = index.min(order.len());
    order.splice(at..at, screens);
    project.manifest.screens = order;
    project.save_manifest()?;
    Ok(())
}

/// Puts screens in a section, or in none, one after another from `index`, which
/// counts as in [`place_screen`] but leaves all of them out.
pub fn place_screens(
    project: &mut Project,
    screens: &[&str],
    section: Option<&str>,
    index: usize,
) -> Result<(), EditError> {
    if screens.len() > 1 {
        // Out of the way first, so that `index` counts only the others.
        for screen in screens {
            place_screen(project, screen, section, usize::MAX)?;
        }
    }
    for (i, screen) in screens.iter().enumerate() {
        place_screen(project, screen, section, index.saturating_add(i))?;
    }
    Ok(())
}

/// Puts a screen in a section, or in none, at `index` among the production
/// screens there. With no section, those are the screens in none and the
/// sections, as each stands in one place. Sections other than the one a screen
/// leaves stay where they are. An exploration has no order, so only its section
/// changes.
pub fn place_screen(
    project: &mut Project,
    screen: &str,
    section: Option<&str>,
    index: usize,
) -> Result<(), EditError> {
    if !project.screens.contains_key(screen) {
        return Err(EditError::NoScreen(screen.to_owned()));
    }
    let id = || screen.to_owned();
    let now = project.section_of(screen).map(|s| s.doc.id.clone());
    if let Some(section) = section {
        find(project, section)?;
        if now.as_deref() != Some(section) {
            let add = vec![id()];
            let change = SectionChange {
                add,
                ..Default::default()
            };
            set_section(project, section, &change)?;
        }
    } else {
        // Every section that lists it, as a second one would get it next.
        let listed = project.sections.values();
        let listed: Vec<_> = listed
            .filter(|s| s.doc.screens.contains(screen))
            .map(|s| s.doc.id.clone())
            .collect();
        for section in listed {
            let remove = vec![id()];
            let change = SectionChange {
                remove,
                ..Default::default()
            };
            set_section(project, &section, &change)?;
        }
    }
    if !project.is_production(screen) {
        return Ok(());
    }

    let before = project.screen_order();
    let mut order = before.clone();
    let place = |order: &[String], id: &String| order.iter().position(|s| s == id);
    if let Some(section) = section {
        let shown = project.section(section).map(|s| s.screens);
        let mut members = shown.unwrap_or_default();
        members.retain(|s| s != screen && project.is_production(s));
        let index = index.min(members.len());
        if now.as_deref() == Some(section) {
            // Its screens trade places, so the section stays where it is.
            members.insert(index, id());
            let mut next = members.iter().cloned();
            for slot in order.iter_mut().filter(|s| members.contains(s)) {
                *slot = next.next().expect("a screen for each place");
            }
        } else if !members.is_empty() {
            order.retain(|s| s != screen);
            let at = match index {
                0 => place(&order, &members[0]),
                i => place(&order, &members[i - 1]).map(|at| at + 1),
            };
            order.insert(at.unwrap_or(order.len()), id());
        }
    } else {
        order.retain(|s| s != screen);
        // The first screen of each section, and the screens in none.
        let mut seen = BTreeSet::new();
        let mut stands = order.iter().filter(|s| match project.section_of(s) {
            Some(section) => seen.insert(&section.doc.id),
            None => true,
        });
        let next = stands.nth(index).cloned();
        let at = next.and_then(|s| place(&order, &s));
        order.insert(at.unwrap_or(order.len()), id());
    }
    if order != before {
        project.manifest.screens = order;
        project.save_manifest()?;
    }
    Ok(())
}

fn save(project: &mut Project, section: Loaded<Section>) -> Result<(), EditError> {
    project.save_text(&section.path, &to_canonical_json(&section.doc))?;
    project.sections.insert(section.doc.id.clone(), section);
    Ok(())
}
