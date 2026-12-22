//! Sections as people see them: which one each screen is in, the order of the
//! sections and of the screens and notes in them. A section's file only says
//! which screens it has. Their order comes from the project's screen order.

use crate::model::{Section, SectionNote};
use crate::project::{Loaded, Project};
use serde::Serialize;
use std::collections::BTreeSet;

/// A section as it is shown.
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SectionInfo {
    pub id: String,
    pub name: String,
    pub file: String,
    /// The screens it shows, in order: without those that don't exist or that
    /// another section keeps.
    pub screens: Vec<String>,
    pub columns: Option<u32>,
    /// In reading order.
    pub notes: Vec<NoteInfo>,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct NoteInfo {
    pub id: String,
    pub text: String,
    /// The screen it follows, or none when it comes before the first one.
    pub after: Option<String>,
}

impl Project {
    /// The section a screen is in. When two list it, the first by id keeps it.
    pub fn section_of(&self, screen: &str) -> Option<&Loaded<Section>> {
        self.sections
            .values()
            .find(|s| s.doc.screens.contains(screen))
    }

    /// The sections in the order they are shown, each with its screens in
    /// order. A section stands where its first screen does, and one with no
    /// production screen comes last.
    pub fn ordered_sections(&self) -> Vec<SectionInfo> {
        if self.sections.is_empty() {
            return Vec::new();
        }
        let order = self.screen_order();
        let mut found: Vec<(usize, SectionInfo)> = self
            .sections
            .values()
            .map(|section| {
                let info = self.section_info(section, &order);
                let place = order.iter().position(|id| info.screens.contains(id));
                (place.unwrap_or(usize::MAX), info)
            })
            .collect();
        // Stable, so sections in the same place stay ordered by id.
        found.sort_by_key(|(place, _)| *place);
        found.into_iter().map(|(_, info)| info).collect()
    }

    /// One section as it is shown.
    pub fn section(&self, id: &str) -> Option<SectionInfo> {
        let section = self.sections.get(id)?;
        Some(self.section_info(section, &self.screen_order()))
    }

    fn section_info(&self, section: &Loaded<Section>, order: &[String]) -> SectionInfo {
        let doc = &section.doc;
        let mut screens = self.in_order(&doc.screens, order);
        screens.retain(|id| self.section_of(id).is_some_and(|s| s.doc.id == doc.id));
        let place = |note: &SectionNote| {
            let after = note.after.as_ref()?;
            screens.iter().position(|id| id == after)
        };
        let mut notes: Vec<_> = doc.notes.iter().map(|(id, n)| (place(n), id, n)).collect();
        notes.sort_by_key(|(place, ..)| *place);
        let notes = notes
            .into_iter()
            .map(|(place, id, note)| NoteInfo {
                id: id.clone(),
                text: note.text.clone(),
                after: place.map(|i| screens[i].clone()),
            })
            .collect();
        SectionInfo {
            id: doc.id.clone(),
            name: doc.name.clone(),
            file: section.path.clone(),
            screens,
            columns: doc.columns,
            notes,
        }
    }

    /// The screens of a group in the order to show them: production screens in
    /// `order`, each followed by its explorations, then the other explorations.
    pub(crate) fn in_order(&self, group: &BTreeSet<String>, order: &[String]) -> Vec<String> {
        let explorations: Vec<_> = self
            .explorations()
            .into_iter()
            .filter(|s| group.contains(&s.doc.id))
            .collect();
        let mut out = Vec::new();
        for id in order.iter().filter(|id| group.contains(*id)) {
            out.push(id.clone());
            let of = explorations
                .iter()
                .filter(|s| s.doc.explores.as_ref() == Some(id));
            out.extend(of.map(|s| s.doc.id.clone()));
        }
        for exploration in explorations {
            if !out.contains(&exploration.doc.id) {
                out.push(exploration.doc.id.clone());
            }
        }
        out
    }
}
