//! Where every screen and note of a project sits when a canvas shows them all. Nothing
//! is stored: the places come from the screen order, the sections and how many
//! screens a section has in a row.

use crate::project::Project;
use crate::sections::{NoteInfo, SectionInfo};
use serde::Serialize;
use std::collections::HashSet;

/// Space between screens, in points.
pub const GAP: f64 = 120.0;
/// Space above and below a section, whose name goes there too. More than
/// between rows, so that where one ends is clear when zoomed out.
pub const SECTION_GAP: f64 = 280.0;
/// Space inside a section around its screens.
pub const SECTION_PADDING: f64 = 60.0;
/// The same above its first row, where the names of those screens go. As much
/// as between rows, so a name fits in both at any zoom.
pub const SECTION_TOP: f64 = GAP;
/// The room for a note, beside the screen it follows.
pub const NOTE_WIDTH: f64 = 420.0;
/// Between notes that follow the same screen, which stand on top of each other.
pub const NOTE_GAP: f64 = 40.0;
/// Notes share the height of their row, but each has at least this.
pub const NOTE_HEIGHT: f64 = 200.0;
/// Screens in a row where nothing says how many.
pub const COLUMNS: usize = 5;
/// The room for screens in a section that has none.
const EMPTY: (f64, f64) = (390.0, 240.0);

/// A canvas with every screen in its base design. Screens, notes and sections
/// never overlap another of their kind, nor a note a screen, but coordinates can be negative: screens in sections line
/// up with those outside, so a section starts to the left of them.
#[derive(Serialize, Clone, Debug, Default, PartialEq)]
pub struct AllScreens {
    /// In the order to show and read them.
    pub screens: Vec<PlacedScreen>,
    pub sections: Vec<PlacedSection>,
    /// In reading order.
    pub notes: Vec<PlacedNote>,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct PlacedScreen {
    pub id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub section: Option<String>,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

/// The area a section covers, with the space around its screens.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct PlacedSection {
    pub id: String,
    /// Screens in its fullest row, at least 1.
    pub columns: usize,
    /// Where its right edge would be with 1 screen in a row, with 2 and so on,
    /// up to all of them in one.
    pub edges: Vec<f64>,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

/// The room for a section's note. What it says is with the section.
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PlacedNote {
    pub id: String,
    pub section: String,
    /// How many of `screens` are read before it.
    pub screens_before: usize,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl Project {
    /// Every screen in rows from the top: the screens in no section and the
    /// sections as they come in the screen order, then the sections with no
    /// production screen, then the explorations in no section. Each section,
    /// and each run of screens between two, starts a new row.
    pub fn all_screens(&self) -> AllScreens {
        let mut canvas = AllScreens::default();
        let mut y = 0.0;
        let sections = self.ordered_sections();
        let mut placed = HashSet::new();
        let mut loose = Vec::new();
        for id in self.screen_order() {
            let Some(section) = self.section_of(&id) else {
                loose.push(id);
                continue;
            };
            if placed.insert(section.doc.id.as_str()) {
                canvas.add(self, &std::mem::take(&mut loose), None, &mut y);
                if let Some(info) = sections.iter().find(|s| s.id == section.doc.id) {
                    canvas.add(self, &info.screens, Some(info), &mut y);
                }
            }
        }
        canvas.add(self, &loose, None, &mut y);
        let mut after_screens = !loose.is_empty();
        for info in sections.iter().filter(|s| !placed.contains(s.id.as_str())) {
            canvas.add(self, &info.screens, Some(info), &mut y);
            after_screens = false;
        }
        if after_screens {
            // No section between them and the explorations.
            y += GAP - SECTION_GAP;
        }
        let explorations = self.explorations().into_iter().map(|s| s.doc.id.clone());
        let loose: Vec<_> = explorations
            .filter(|id| self.section_of(id).is_none())
            .collect();
        canvas.add(self, &loose, None, &mut y);
        canvas
    }
}

impl AllScreens {
    /// Adds rows of screens at `y`, and moves it to where the next ones go. A
    /// section's notes stand in the row of the screen they follow, and don't
    /// count as screens in that row.
    fn add(
        &mut self,
        project: &Project,
        ids: &[String],
        section: Option<&SectionInfo>,
        y: &mut f64,
    ) {
        self.add_rows(project, ids, section, y);
        let (Some(section), Some(last)) = (section, self.sections.last_mut()) else {
            return;
        };
        let edge = |columns: usize| {
            let mut section = section.clone();
            section.columns = u32::try_from(columns).ok();
            let mut alone = AllScreens::default();
            alone.add_rows(project, ids, Some(&section), &mut 0.0);
            alone.sections[0].x + alone.sections[0].width
        };
        last.edges = (1..=ids.len()).map(edge).collect();
    }

    fn add_rows(
        &mut self,
        project: &Project,
        ids: &[String],
        section: Option<&SectionInfo>,
        y: &mut f64,
    ) {
        if ids.is_empty() && section.is_none() {
            return;
        }
        let (padding, above) = match section {
            Some(_) => (SECTION_PADDING, SECTION_TOP),
            None => (0.0, 0.0),
        };
        let columns = section.and_then(|s| s.columns);
        let columns = columns.map_or(COLUMNS, |c| c.max(1) as usize);
        let top = *y + above;
        let (mut width, mut bottom) = if ids.is_empty() {
            (EMPTY.0, top + EMPTY.1)
        } else {
            (0.0, top)
        };
        // A section with no screens can still have notes, in a row of their own.
        let rows: Vec<&[String]> = if ids.is_empty() {
            vec![&[]]
        } else {
            ids.chunks(columns).collect()
        };
        for (i, row) in rows.into_iter().enumerate() {
            let row_y = if i == 0 { top } else { bottom + GAP };
            let screens = row.iter().filter_map(|id| project.screen(id));
            let tallest = screens.map(|s| s.doc.height).fold(0.0, f64::max);
            let height = if row.is_empty() { EMPTY.1 } else { tallest };
            bottom = f64::max(bottom, row_y + height);
            let mut x = 0.0;
            let first = (i == 0).then_some(None);
            for after in first.into_iter().chain(row.iter().map(Some)) {
                if let Some(screen) = after.and_then(|id| project.screen(id)).map(|s| &s.doc) {
                    self.screens.push(PlacedScreen {
                        id: screen.id.clone(),
                        section: section.map(|s| s.id.clone()),
                        x,
                        y: row_y,
                        width: screen.width,
                        height: screen.height,
                    });
                    width = f64::max(width, x + screen.width);
                    x += screen.width + GAP;
                }
                let Some(section) = section else { continue };
                let follows = |n: &&NoteInfo| n.after.as_ref() == after;
                let notes: Vec<_> = section.notes.iter().filter(follows).collect();
                if notes.is_empty() {
                    continue;
                }
                let count = notes.len() as f64;
                let share = (height - NOTE_GAP * (count - 1.0)) / count;
                let share = share.max(NOTE_HEIGHT);
                let mut note_y = row_y;
                for note in notes {
                    self.notes.push(PlacedNote {
                        id: note.id.clone(),
                        section: section.id.clone(),
                        screens_before: self.screens.len(),
                        x,
                        y: note_y,
                        width: NOTE_WIDTH,
                        height: share,
                    });
                    bottom = f64::max(bottom, note_y + share);
                    note_y += share + NOTE_GAP;
                }
                width = f64::max(width, x + NOTE_WIDTH);
                x += NOTE_WIDTH + GAP;
            }
        }
        if let Some(section) = section {
            self.sections.push(PlacedSection {
                id: section.id.clone(),
                columns: columns.min(ids.len()).max(1),
                edges: Vec::new(),
                x: -padding,
                y: *y,
                width: width + 2.0 * padding,
                height: bottom + padding - *y,
            });
        }
        *y = bottom + padding + SECTION_GAP;
    }
}
